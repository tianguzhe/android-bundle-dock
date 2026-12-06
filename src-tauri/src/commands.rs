//! IPC surface between the React front end and the installer core.
//!
//! Every command that touches the file system, spawns tools or waits on a
//! child process runs on the blocking pool, so the webview never stalls.
//! Errors cross the boundary as display strings; `{:#}` keeps the anyhow
//! context chain that the core modules attach.

use std::{
    fs,
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    thread,
};

use anyhow::{Context as _, Result, bail};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State, async_runtime};

use crate::{
    aab, audit, device_watch,
    install::{self, Event, Stage},
    process::{Cancellation, Cancelled},
    settings::{self, Appearance, Credentials, Settings, Signing, SigningMode},
    signature::{self, Comparison},
    tools::{Device, Toolchain},
};

type CommandResult<T> = Result<T, String>;

/// Background tasks that a newer request (or the user) may cancel.
#[derive(Default)]
pub struct Tasks {
    install: Mutex<Option<Cancellation>>,
    audit: Mutex<Option<Cancellation>>,
    signature: Mutex<Option<Cancellation>>,
    aliases: Mutex<Option<Cancellation>>,
    device_watch: Mutex<Option<Cancellation>>,
    toolchain: Arc<Mutex<Option<Toolchain>>>,
}

impl Tasks {
    /// Cancels every active background task and watcher (e.g. on app exit).
    pub fn cancel_all(&self) {
        for slot in [
            &self.install,
            &self.audit,
            &self.signature,
            &self.aliases,
            &self.device_watch,
        ] {
            if let Some(cancel) = lock(slot).take() {
                cancel.request();
            }
        }
    }
}

fn lock<T>(slot: &Mutex<T>) -> MutexGuard<'_, T> {
    // The guarded values are plain cancellation flags or cached tool paths, so
    // a panic elsewhere cannot leave them inconsistent; recover instead of poisoning.
    slot.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Returns the cached toolchain when it already satisfies `ready`, otherwise
/// rediscovers tools and refreshes the cache.
fn resolve_toolchain(
    cache: &Mutex<Option<Toolchain>>,
    ready: impl FnOnce(&Toolchain) -> bool,
) -> Toolchain {
    if let Some(tools) = lock(cache).as_ref().filter(|tools| ready(tools)).cloned() {
        return tools;
    }
    let discovered = Toolchain::discover();
    *lock(cache) = Some(discovered.clone());
    discovered
}

/// Cancels whatever task occupies `slot` and registers a fresh token.
fn supersede(slot: &Mutex<Option<Cancellation>>) -> Cancellation {
    let cancellation = Cancellation::default();
    if let Some(previous) = lock(slot).replace(cancellation.clone()) {
        previous.request();
    }
    cancellation
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T> + Send + 'static,
) -> CommandResult<T> {
    async_runtime::spawn_blocking(work)
        .await
        .map_err(|error| error.to_string())?
        .map_err(|error| format!("{error:#}"))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsView {
    theme_mode: Appearance,
    signing_mode: SigningMode,
    log_directory: PathBuf,
    data_directory: PathBuf,
    signing: Signing,
}

impl From<Settings> for SettingsView {
    fn from(settings: Settings) -> Self {
        Self {
            theme_mode: settings.theme_mode,
            signing_mode: settings.signing_mode,
            log_directory: settings.log_directory(),
            data_directory: settings::data_dir(),
            signing: settings.signing(),
        }
    }
}

fn update_settings(
    change: impl FnOnce(&mut Settings) -> Result<()> + Send + 'static,
) -> impl FnOnce() -> Result<SettingsView> + Send + 'static {
    move || settings::update(change).map(SettingsView::from)
}

#[tauri::command]
pub async fn load_settings() -> CommandResult<SettingsView> {
    blocking(|| settings::load().map(SettingsView::from)).await
}

#[tauri::command]
pub async fn set_theme(mode: Appearance) -> CommandResult<SettingsView> {
    blocking(update_settings(move |settings| {
        settings.theme_mode = mode;
        Ok(())
    }))
    .await
}

#[tauri::command]
pub async fn set_signing_mode(mode: SigningMode) -> CommandResult<SettingsView> {
    blocking(update_settings(move |settings| {
        settings.signing_mode = mode;
        Ok(())
    }))
    .await
}

/// `None` restores the default directory inside the app data folder.
#[tauri::command]
pub async fn set_log_directory(directory: Option<PathBuf>) -> CommandResult<SettingsView> {
    blocking(update_settings(move |settings| {
        if directory.as_deref().is_some_and(|path| !path.is_dir()) {
            bail!("请选择有效的日志目录");
        }
        settings.log_directory = directory;
        Ok(())
    }))
    .await
}

/// Stores credentials by keystore fingerprint and, when known, by package
/// name so the next bundle with that package restores them automatically.
#[tauri::command]
pub async fn save_signing(
    signing: Signing,
    package: Option<String>,
) -> CommandResult<SettingsView> {
    blocking(update_settings(move |settings| {
        settings.save_signing(signing, package.as_deref())
    }))
    .await
}

/// Returns the first problem with a custom signing setup, or `None` when it
/// is complete. The keystore check hits the file system.
#[tauri::command]
pub async fn validate_signing(signing: Signing) -> CommandResult<Option<String>> {
    blocking(move || Ok(signing.validate().err().map(|error| error.to_string()))).await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BundleView {
    kind: aab::PackageKind,
    path: PathBuf,
    name: String,
    size_label: String,
    package: Option<String>,
    version: Option<String>,
    version_code: Option<String>,
    app_name: Option<String>,
    saved_signing: Option<Signing>,
}

#[tauri::command]
pub async fn inspect_bundle(path: PathBuf) -> CommandResult<BundleView> {
    blocking(move || {
        let bundle = aab::inspect(path)?;
        // A broken settings file must not block inspection; it only loses the
        // convenience of restoring saved credentials.
        let saved_signing = if bundle.kind == aab::PackageKind::Aab {
            bundle
                .package
                .as_deref()
                .and_then(|package| settings::load().ok()?.signing_for_package(package))
        } else {
            None
        };
        Ok(BundleView {
            kind: bundle.kind,
            name: bundle.name(),
            size_label: bundle.size_label(),
            path: bundle.path,
            package: bundle.package,
            version: bundle.version,
            version_code: bundle.version_code,
            app_name: bundle.app_name,
            saved_signing,
        })
    })
    .await
}

/// Runs the Google Play pre-submission checks on a bundle.
#[tauri::command]
pub async fn audit_bundle(
    tasks: State<'_, Tasks>,
    path: PathBuf,
) -> CommandResult<Option<audit::Report>> {
    let cancel = supersede(&tasks.audit);
    let toolchain = Arc::clone(&tasks.toolchain);
    blocking(move || {
        if cancel.is_cancelled() {
            return Ok(None);
        }
        let keytool = resolve_toolchain(&toolchain, Toolchain::has_keytool).keytool;
        let report = audit::audit(&path, keytool.as_deref(), &cancel);
        if cancel.is_cancelled() {
            return Ok(None);
        }
        report.map(Some)
    })
    .await
}

#[tauri::command]
pub fn cancel_audit(tasks: State<'_, Tasks>) {
    if let Some(cancel) = lock(&tasks.audit).take() {
        cancel.request();
    }
}

#[tauri::command]
pub fn cancel_signature(tasks: State<'_, Tasks>) {
    if let Some(cancel) = lock(&tasks.signature).take() {
        cancel.request();
    }
}

#[tauri::command]
pub fn cancel_aliases(tasks: State<'_, Tasks>) {
    if let Some(cancel) = lock(&tasks.aliases).take() {
        cancel.request();
    }
}

#[tauri::command]
pub async fn keystore_credentials(path: PathBuf) -> CommandResult<Credentials> {
    blocking(move || settings::load()?.credentials_for(&path)).await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolsView {
    adb: Option<PathBuf>,
    java: Option<PathBuf>,
    bundletool: Option<PathBuf>,
    jarsigner: Option<PathBuf>,
    keytool: Option<PathBuf>,
    ready: bool,
}

impl From<Toolchain> for ToolsView {
    fn from(tools: Toolchain) -> Self {
        Self {
            ready: tools.ready(),
            adb: tools.adb,
            java: tools.java,
            bundletool: tools.bundletool,
            jarsigner: tools.jarsigner,
            keytool: tools.keytool,
        }
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceView {
    #[serde(flatten)]
    device: Device,
    name: String,
    status_label: String,
    ready: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceList {
    devices: Vec<DeviceView>,
    error: Option<String>,
}

impl From<Result<Vec<Device>>> for DeviceList {
    fn from(result: Result<Vec<Device>>) -> Self {
        match result {
            Ok(devices) => Self {
                devices: devices
                    .into_iter()
                    .map(|device| DeviceView {
                        name: device.name().replace('_', " "),
                        status_label: device.status_label().to_owned(),
                        ready: device.ready(),
                        device,
                    })
                    .collect(),
                error: None,
            },
            Err(error) => Self {
                devices: Vec::new(),
                error: Some(format!("{error:#}")),
            },
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanResult {
    tools: ToolsView,
    devices: DeviceList,
}

/// Rediscovers the toolchain, lists devices once, then keeps pushing
/// `devices` events from an adb watcher until the next scan replaces it.
#[tauri::command]
pub async fn scan(app: AppHandle, tasks: State<'_, Tasks>) -> CommandResult<ScanResult> {
    let watch = supersede(&tasks.device_watch);
    let toolchain = Arc::clone(&tasks.toolchain);
    let (tools, devices) = blocking(move || {
        let tools = Toolchain::discover();
        *lock(&toolchain) = Some(tools.clone());
        let devices = tools.scan();
        Ok((tools, devices))
    })
    .await?;
    if let Some(adb) = tools.adb.clone() {
        // A newer scan may already have cancelled this token; the watcher then
        // returns immediately instead of emitting stale lists.
        thread::spawn(move || {
            device_watch::watch(&adb, &watch, |result| {
                if !watch.is_cancelled() {
                    let _ = app.emit("devices", DeviceList::from(result));
                }
            });
        });
    }
    Ok(ScanResult {
        tools: tools.into(),
        devices: devices.into(),
    })
}

/// Compares the bundle certificate with the selected keystore alias.
/// Returns `None` when a newer comparison superseded this one.
#[tauri::command]
pub async fn compare_signature(
    tasks: State<'_, Tasks>,
    aab: PathBuf,
    signing: Signing,
) -> CommandResult<Option<Comparison>> {
    let cancel = supersede(&tasks.signature);
    let toolchain = Arc::clone(&tasks.toolchain);
    blocking(move || {
        let tools = resolve_toolchain(&toolchain, |tools| {
            tools.has_keytool() && tools.has_jarsigner()
        });
        let (Some(keytool), Some(jarsigner)) = (tools.keytool, tools.jarsigner) else {
            bail!("请安装包含 keytool 和 jarsigner 的 JDK");
        };
        match signature::compare(&aab, &signing, &keytool, &jarsigner, &cancel) {
            Ok(comparison) => Ok(Some(comparison)),
            Err(_) if cancel.is_cancelled() => Ok(None),
            Err(error) => Err(error),
        }
    })
    .await
}

/// Reads the signing-capable aliases of a keystore. Returns `None` when a
/// newer request (the user kept typing the password) superseded this one.
#[tauri::command]
pub async fn list_aliases(
    tasks: State<'_, Tasks>,
    keystore: PathBuf,
    password: String,
) -> CommandResult<Option<Vec<String>>> {
    let cancel = supersede(&tasks.aliases);
    let toolchain = Arc::clone(&tasks.toolchain);
    blocking(move || {
        let keytool = resolve_toolchain(&toolchain, Toolchain::has_keytool)
            .keytool
            .context("请安装包含 keytool 的 JDK")?;
        match signature::list_aliases(&keystore, &password, &keytool, &cancel) {
            Ok(aliases) => Ok(Some(aliases)),
            Err(_) if cancel.is_cancelled() => Ok(None),
            Err(error) => Err(error),
        }
    })
    .await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallRequest {
    device: Device,
    #[serde(flatten)]
    source: InstallSource,
}

#[derive(Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "lowercase",
    rename_all_fields = "camelCase"
)]
enum InstallSource {
    Aab {
        aab: PathBuf,
        mode: SigningMode,
        signing: Signing,
        remove_mapping: bool,
    },
    Apk {
        apk: PathBuf,
    },
}

#[derive(Serialize)]
#[serde(rename_all = "lowercase")]
pub enum InstallOutcome {
    Completed,
    Cancelled,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct StagePayload {
    stage: Stage,
    label: &'static str,
    percent: u8,
}

/// Runs one install at a time. Progress arrives as `install-stage` and
/// `install-log` events; failures are returned as the command error.
#[tauri::command]
pub async fn start_install(
    app: AppHandle,
    tasks: State<'_, Tasks>,
    request: InstallRequest,
) -> CommandResult<InstallOutcome> {
    let cancel = {
        let mut slot = lock(&tasks.install);
        if slot.is_some() {
            return Err("已有安装任务正在进行".into());
        }
        slot.insert(Cancellation::default()).clone()
    };
    let toolchain = Arc::clone(&tasks.toolchain);
    let result = blocking(move || {
        let emit = |event| {
            let _ = match event {
                Event::Stage(stage) => app.emit(
                    "install-stage",
                    StagePayload {
                        stage,
                        label: stage.label(),
                        percent: stage.percent(),
                    },
                ),
                Event::Log(lines) => app.emit("install-log", lines),
            };
        };
        let outcome = match request.source {
            InstallSource::Aab {
                aab,
                mode,
                signing,
                remove_mapping,
            } => {
                let need_keytool = mode == SigningMode::Debug;
                let tools = resolve_toolchain(&toolchain, |tools| {
                    tools.has_install_tools(remove_mapping)
                        && (!need_keytool || tools.has_keytool())
                });
                install::run(
                    install::Request {
                        aab,
                        device: request.device,
                        mode,
                        signing,
                        remove_mapping,
                    },
                    &tools,
                    &cancel,
                    emit,
                )
            }
            InstallSource::Apk { apk } => {
                let tools = resolve_toolchain(&toolchain, Toolchain::has_adb);
                install::run_apk(&apk, &request.device, &tools, &cancel, emit)
            }
        };
        match outcome {
            Ok(()) => Ok(InstallOutcome::Completed),
            Err(error) if error.is::<Cancelled>() => Ok(InstallOutcome::Cancelled),
            Err(error) => Err(error),
        }
    })
    .await;
    // Release the slot on every path, including worker panics.
    *lock(&tasks.install) = None;
    result
}

#[tauri::command]
pub fn cancel_install(tasks: State<'_, Tasks>) {
    if let Some(cancel) = lock(&tasks.install).as_ref() {
        cancel.request();
    }
}

#[tauri::command]
pub async fn clean_temporary_files() -> CommandResult<usize> {
    blocking(install::clean_temporary_files).await
}

/// Writes exported logs. The path always comes from a native save dialog.
#[tauri::command]
pub async fn write_text_file(path: PathBuf, contents: String) -> CommandResult<()> {
    blocking(move || {
        fs::write(&path, contents).with_context(|| format!("无法写入 {}", path.display()))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_install_requests_with_the_correct_package_fields() -> Result<()> {
        let device = json!({ "serial": "test-device", "state": "device", "model": null });
        let apk: InstallRequest = serde_json::from_value(json!({
            "kind": "apk",
            "apk": "/tmp/Test Build.APK",
            "device": device,
        }))?;
        assert_eq!(apk.device.serial, "test-device");
        assert!(matches!(apk.source, InstallSource::Apk { apk }
            if apk == std::path::Path::new("/tmp/Test Build.APK")));

        let aab: InstallRequest = serde_json::from_value(json!({
            "kind": "aab",
            "aab": "/tmp/Test Build.aab",
            "device": device,
            "mode": "custom",
            "signing": { "keystore": null, "credentials": {"alias": "upload"} },
            "removeMapping": true,
        }))?;
        assert!(
            matches!(aab.source, InstallSource::Aab { aab, remove_mapping: true, .. }
            if aab == std::path::Path::new("/tmp/Test Build.aab"))
        );
        Ok(())
    }
}
