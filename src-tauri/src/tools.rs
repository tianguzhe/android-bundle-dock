use std::{
    env,
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::{
    process::{self, Cancellation},
    settings,
};

#[derive(Clone, Default)]
pub struct Toolchain {
    pub adb: Option<PathBuf>,
    pub java: Option<PathBuf>,
    pub bundletool: Option<PathBuf>,
    pub jarsigner: Option<PathBuf>,
    pub keytool: Option<PathBuf>,
}

impl Toolchain {
    pub fn discover() -> Self {
        let roots = runtime_roots();
        let adb = find_adb(&roots);
        let java = runtime_tool(&roots, "java", "java/bin")
            .or_else(|| {
                java_home()
                    .map(|path| path.join("bin").join(executable_name("java")))
                    .filter(|path| is_executable(path))
            })
            .or_else(|| from_path("java"));
        let jdk_tool = |name: &str| {
            java.as_ref()
                .and_then(|java| java.parent())
                .map(|dir| dir.join(executable_name(name)))
                .filter(|path| is_executable(path))
                .or_else(|| runtime_tool(&roots, name, "java/bin"))
                .or_else(|| from_path(name))
        };
        let keytool = jdk_tool("keytool");
        let jarsigner = jdk_tool("jarsigner");
        let bundletool = roots
            .iter()
            .map(|root| root.join("bundletool.jar"))
            .find(|path| path.is_file());
        Self {
            adb,
            java,
            bundletool,
            jarsigner,
            keytool,
        }
    }

    pub fn ready(&self) -> bool {
        self.adb.is_some() && self.java.is_some() && self.bundletool.is_some()
    }

    pub fn has_adb(&self) -> bool {
        self.adb.as_deref().is_some_and(is_executable)
    }

    pub fn has_keytool(&self) -> bool {
        self.keytool.as_deref().is_some_and(is_executable)
    }

    pub fn has_jarsigner(&self) -> bool {
        self.jarsigner.as_deref().is_some_and(is_executable)
    }

    pub fn has_install_tools(&self, need_jarsigner: bool) -> bool {
        self.has_adb()
            && self.java.as_deref().is_some_and(is_executable)
            && self.bundletool.as_deref().is_some_and(Path::is_file)
            && (!need_jarsigner || self.has_jarsigner())
    }

    pub fn scan(&self) -> Result<Vec<Device>> {
        let adb = self
            .adb
            .as_deref()
            .context("找不到 adb，请检查工具链设置")?;
        scan_devices(adb)
    }
}

fn find_adb(roots: &[PathBuf]) -> Option<PathBuf> {
    let exe = executable_name("adb");
    let sdk_roots = env::var_os("ANDROID_HOME")
        .into_iter()
        .chain(env::var_os("ANDROID_SDK_ROOT"))
        .map(PathBuf::from)
        .chain(cfg!(target_os = "macos").then(|| settings::user_dir().join("Library/Android/sdk")))
        .chain(
            cfg!(windows)
                .then(|| env::var_os("LOCALAPPDATA").map(PathBuf::from))
                .flatten()
                .map(|path| path.join("Android/Sdk")),
        );
    runtime_tool(roots, "adb", "adb")
        .or_else(|| {
            sdk_roots
                .map(|sdk| sdk.join("platform-tools").join(&exe))
                .find(|path| is_executable(path))
        })
        .or_else(|| from_path("adb"))
}

fn runtime_tool(roots: &[PathBuf], name: &str, directory: &str) -> Option<PathBuf> {
    let platform = if cfg!(windows) { "windows" } else { "macos" };
    let arch = if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x64"
    };
    let exe = executable_name(name);
    roots
        .iter()
        .map(|root| root.join(platform).join(arch))
        .flat_map(|root| [root.join(directory).join(&exe), root.join(&exe)])
        .find(|path| is_executable(path))
}

pub(crate) fn scan_devices(adb: &Path) -> Result<Vec<Device>> {
    scan_devices_with(adb, &Cancellation::default())
}

pub(crate) fn scan_devices_with(adb: &Path, cancel: &Cancellation) -> Result<Vec<Device>> {
    let mut command = process::command(adb);
    command.args(["devices", "-l"]);
    let output = process::capture_stdout_with(
        command,
        "adb 获取设备列表失败",
        Duration::from_secs(15),
        cancel,
        &[],
    )?;
    Ok(parse_devices(&output))
}

fn runtime_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    roots.extend(env::var_os("AAB_RUNTIME_ROOT").map(PathBuf::from));
    if let Some(dir) = env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_owned))
    {
        if cfg!(target_os = "macos") {
            roots.push(dir.join("../Resources/runtime"));
        }
        roots.push(dir.join("resources/runtime"));
        roots.push(dir.join("runtime"));
    }
    if let Ok(dir) = env::current_dir() {
        roots.push(dir.join("resources/runtime"));
    }
    roots.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("../resources/runtime"));
    roots
}

fn java_home() -> Option<PathBuf> {
    if let Some(home) = env::var_os("JAVA_HOME") {
        let path = PathBuf::from(home);
        if is_executable(&path.join("bin").join(executable_name("java"))) {
            return Some(path);
        }
    }
    #[cfg(target_os = "macos")]
    {
        let output = process::command(Path::new("/usr/libexec/java_home"))
            .output()
            .ok()?;
        if output.status.success() {
            return Some(PathBuf::from(
                String::from_utf8_lossy(&output.stdout).trim(),
            ));
        }
    }
    None
}

fn executable_name(name: &str) -> String {
    format!("{name}{}", env::consts::EXE_SUFFIX)
}

fn from_path(name: &str) -> Option<PathBuf> {
    let path = env::var_os("PATH")?;
    env::split_paths(&path)
        .map(|dir| dir.join(executable_name(name)))
        .find(|path| is_executable(path))
}

fn is_executable(path: &Path) -> bool {
    let Ok(metadata) = path.metadata() else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o111 == 0 {
            return false;
        }
    }
    metadata.is_file()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    pub serial: String,
    pub state: String,
    pub model: Option<String>,
}

impl Device {
    pub fn ready(&self) -> bool {
        self.state == "device"
    }

    pub fn name(&self) -> &str {
        self.model.as_deref().unwrap_or(&self.serial)
    }

    pub fn status_label(&self) -> &str {
        match self.state.as_str() {
            "device" => &self.serial,
            "unauthorized" => "未授权 · 请在手机上允许 USB 调试",
            "offline" => "离线",
            state => state,
        }
    }
}

pub(crate) fn parse_devices(output: &str) -> Vec<Device> {
    output
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.starts_with("List of devices") || line.starts_with('*') {
                return None;
            }
            let mut fields = line.split_whitespace();
            let serial = fields.next()?.to_owned();
            let state = fields.next()?;
            let (state, model) = if state == "no" {
                ("no permissions".to_owned(), None)
            } else {
                (
                    state.to_owned(),
                    fields
                        .find_map(|item| item.strip_prefix("model:"))
                        .filter(|name| !name.is_empty())
                        .map(str::to_owned),
                )
            };
            Some(Device {
                serial,
                state,
                model,
            })
        })
        .collect()
}
