use std::{
    env,
    ffi::OsString,
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::{Context, Result, ensure};
use serde::Serialize;

use crate::{
    aab,
    process::{self, Cancellation},
    settings::{self, Credentials, Signing, SigningMode},
    tools::{Device, Toolchain},
};

const TEMP_PREFIX: &str = "aab-installer-rust-";
const LEASE: &str = ".in-use";

/// Progress milestones emitted by [`run`]. Idle, completion, failure and
/// cancellation are UI states derived from the command result instead.
#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Stage {
    Validating,
    Tools,
    Signing,
    Removing,
    Resigning,
    Building,
    Installing,
}

impl Stage {
    pub fn label(self) -> &'static str {
        match self {
            Self::Validating => "验证文件",
            Self::Tools => "检查工具链",
            Self::Signing => "准备签名",
            Self::Removing => "删除混淆映射",
            Self::Resigning => "重新签名",
            Self::Building => "生成 APK Set",
            Self::Installing => "安装应用",
        }
    }

    pub fn percent(self) -> u8 {
        match self {
            Self::Validating => 10,
            Self::Tools => 30,
            Self::Signing => 50,
            Self::Removing => 60,
            Self::Resigning => 65,
            Self::Building => 70,
            Self::Installing => 90,
        }
    }
}

pub enum Event {
    Stage(Stage),
    Log(Vec<String>),
}

pub struct Request {
    pub aab: PathBuf,
    pub device: Device,
    pub signing: Signing,
    pub mode: SigningMode,
    pub remove_mapping: bool,
}

pub fn run_apk(
    apk: &Path,
    device: &Device,
    tools: &Toolchain,
    cancel: &Cancellation,
    emit: impl Fn(Event),
) -> Result<()> {
    emit(Event::Stage(Stage::Validating));
    cancel.check()?;
    ensure!(
        apk.extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("apk")),
        "请选择 .apk 文件"
    );
    ensure!(apk.is_file(), "APK 文件已不存在");
    ensure!(device.ready(), "请选择一台已授权的 Android 设备");

    emit(Event::Stage(Stage::Tools));
    let adb = tools.adb.as_deref().context("找不到 adb")?;
    emit(Event::Log(vec![format!("adb：{}", adb.display())]));

    emit(Event::Stage(Stage::Installing));
    let mut command = process::command(adb);
    command
        .args(["-s", &device.serial, "install", "-r"])
        .arg(apk);
    process::run(command, "安装 APK 失败", cancel, &[], |lines| {
        emit(Event::Log(lines));
    })?;
    emit(Event::Log(vec![format!("安装成功：{}", device.name())]));
    Ok(())
}

pub fn run(
    request: Request,
    tools: &Toolchain,
    cancel: &Cancellation,
    emit: impl Fn(Event),
) -> Result<()> {
    let stage = |stage| emit(Event::Stage(stage));
    let log = |line| emit(Event::Log(vec![line]));
    stage(Stage::Validating);
    cancel.check()?;
    ensure!(request.aab.is_file(), "AAB 文件已不存在");
    ensure!(request.device.ready(), "请选择一台已授权的 Android 设备");
    let workspace = tempfile::Builder::new().prefix(TEMP_PREFIX).tempdir()?;
    let lease = File::create_new(workspace.path().join(LEASE))?;
    fs2::FileExt::lock_exclusive(&lease)?;

    stage(Stage::Tools);
    let adb = tools.adb.as_deref().context("找不到 adb")?;
    let java = tools.java.as_deref().context("找不到 Java")?;
    let bundletool = tools
        .bundletool
        .as_deref()
        .context("找不到 bundletool.jar")?;
    let jarsigner = if request.remove_mapping {
        Some(
            tools
                .jarsigner
                .as_deref()
                .context("找不到 jarsigner，请安装完整的 JDK")?,
        )
    } else {
        None
    };
    log(format!("adb：{}", adb.display()));
    log(format!("bundletool：{}", bundletool.display()));

    stage(Stage::Signing);
    let signing = match request.mode {
        SigningMode::Custom => request.signing,
        SigningMode::Debug => debug_signing(tools.keytool.as_deref(), cancel)?,
    };
    let keystore = signing.validate()?;
    let store_password = signing.credentials.password.as_deref().unwrap_or_default();
    let key_password = signing.credentials.key_password();
    let keystore_display = keystore.to_string_lossy();
    let mut secrets = [store_password, key_password, keystore_display.as_ref()];
    secrets.sort_unstable_by_key(|value| std::cmp::Reverse(value.len()));
    log(match request.mode {
        SigningMode::Custom => "签名：自定义 Keystore".into(),
        SigningMode::Debug => "签名：本机调试密钥".into(),
    });

    let run_command = |command, failure: &str| {
        process::run(command, failure, cancel, &secrets, |lines| {
            emit(Event::Log(lines))
        })
    };
    let signed = workspace.path().join("signed.aab");
    let bundle = if let Some(jarsigner) = jarsigner {
        stage(Stage::Removing);
        let filtered = workspace.path().join("without-mapping.aab");
        let removed = aab::remove_mapping(&request.aab, &filtered, cancel)
            .context("移除 AAB 混淆映射失败")?;
        log(format!("已删除 {removed} 个混淆映射和旧签名 ZIP 条目"));

        stage(Stage::Resigning);
        let sign = jarsigner_command(
            jarsigner,
            keystore,
            &filtered,
            &signed,
            &signing.credentials,
        );
        run_command(sign, "重新签名 AAB 失败")?;
        ensure!(signed.is_file(), "jarsigner 未生成签名后的 AAB 文件");
        signed.as_path()
    } else {
        request.aab.as_path()
    };

    stage(Stage::Building);
    let apks = workspace.path().join("output.apks");
    let mut build = bundletool_command(java, bundletool, "build-apks", adb);
    build.args([
        path_arg("--bundle=", bundle),
        path_arg("--output=", &apks),
        path_arg("--ks=", keystore),
        format!("--ks-key-alias={}", signing.credentials.alias).into(),
        password_arg("--ks-pass=", store_password, workspace.path(), "store.pass")?,
        password_arg("--key-pass=", key_password, workspace.path(), "key.pass")?,
    ]);
    if !request.remove_mapping {
        build
            .arg(path_arg("--adb=", adb))
            .arg("--connected-device")
            .arg(format!("--device-id={}", request.device.serial));
    }
    run_command(build, "生成 APK Set 失败")?;
    ensure!(apks.is_file(), "bundletool 未生成 APK Set");

    if request.remove_mapping {
        cancel.check()?;
        let (output_aab, output_apks) = publish_outputs(&request.aab, &signed, &apks)?;
        log(format!("签名后的 AAB：{}", output_aab.display()));
        log(format!("APK Set：{}", output_apks.display()));
    }

    stage(Stage::Installing);
    let mut install = bundletool_command(java, bundletool, "install-apks", adb);
    install
        .arg(path_arg("--adb=", adb))
        .arg(path_arg("--apks=", &apks))
        .arg(format!("--device-id={}", request.device.serial));
    run_command(install, "安装 APK 失败")?;
    log(format!("安装成功：{}", request.device.name()));
    Ok(())
}

fn jarsigner_command(
    jarsigner: &Path,
    keystore: &Path,
    input: &Path,
    output: &Path,
    credentials: &Credentials,
) -> std::process::Command {
    const STORE_PASSWORD: &str = "AAB_INSTALLER_STORE_PASSWORD";
    const KEY_PASSWORD: &str = "AAB_INSTALLER_KEY_PASSWORD";
    let mut command = process::command(jarsigner);
    command
        .arg("-keystore")
        .arg(keystore)
        .env(
            STORE_PASSWORD,
            credentials.password.as_deref().unwrap_or_default(),
        )
        .env(KEY_PASSWORD, credentials.key_password())
        .args([
            "-storepass:env",
            STORE_PASSWORD,
            "-keypass:env",
            KEY_PASSWORD,
        ])
        .arg("-signedjar")
        .arg(output)
        .arg(input)
        .arg(&credentials.alias);
    command
}

fn bundletool_command(java: &Path, jar: &Path, action: &str, adb: &Path) -> std::process::Command {
    let mut command = process::command(java);
    command
        .args(["-Dfile.encoding=UTF-8", "-jar"])
        .arg(jar)
        .arg(action);
    if let Some(dir) = adb.parent() {
        let current = env::var_os("PATH").unwrap_or_default();
        if let Ok(path) =
            env::join_paths(std::iter::once(dir.to_owned()).chain(env::split_paths(&current)))
        {
            command.env("PATH", path);
        }
    }
    command
}

fn path_arg(prefix: &str, path: &Path) -> OsString {
    let mut arg = OsString::from(prefix);
    arg.push(path);
    arg
}

fn password_arg(prefix: &str, password: &str, directory: &Path, name: &str) -> Result<OsString> {
    // bundletool reads the first line from file: passwords.
    if password.contains(['\r', '\n']) {
        return Ok(format!("{prefix}pass:{password}").into());
    }
    let path = directory.join(name);
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(&path)?.write_all(password.as_bytes())?;
    Ok(path_arg(&format!("{prefix}file:"), &path))
}

fn publish_outputs(source: &Path, signed: &Path, apks: &Path) -> Result<(PathBuf, PathBuf)> {
    let mut name = source
        .file_stem()
        .context("无法识别 AAB 文件名")?
        .to_owned();
    name.push("_jarsigner_signed.aab");
    let output_aab = source.with_file_name(name);
    let output_apks = output_aab.with_extension("apks");
    let staged_aab = stage_output(signed, &output_aab)?;
    let staged_apks = stage_output(apks, &output_apks)?;
    staged_aab
        .persist(&output_aab)
        .context("无法写入签名后的 AAB")?;
    staged_apks
        .persist(&output_apks)
        .context("无法写入 APK Set")?;
    Ok((output_aab, output_apks))
}

fn stage_output(path: &Path, destination: &Path) -> Result<tempfile::NamedTempFile> {
    let directory = destination.parent().context("无法定位 AAB 所在目录")?;
    let mut temporary = tempfile::NamedTempFile::new_in(directory)?;
    io::copy(&mut File::open(path)?, &mut temporary)?;
    Ok(temporary)
}

fn debug_signing(keytool: Option<&Path>, cancel: &Cancellation) -> Result<Signing> {
    let directory = settings::user_dir().join(".aab-installer");
    fs::create_dir_all(&directory)?;
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(directory.join("debug.lock"))?;
    loop {
        cancel.check()?;
        match fs2::FileExt::try_lock_exclusive(&lock) {
            Ok(()) => break,
            Err(error) if error.raw_os_error() == fs2::lock_contended_error().raw_os_error() => {
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(error) => return Err(error.into()),
        }
    }
    let keystore = directory.join("debug.keystore");
    let alias = "aab-installer";
    let password = "android";
    if !keystore.is_file() {
        let keytool = keytool.context("找不到 keytool，请安装完整的 JDK")?;
        let temporary = tempfile::tempdir_in(&directory)?;
        let generated = temporary.path().join("debug.keystore");
        let mut command = process::command(keytool);
        command
            .args(["-genkeypair", "-keystore"])
            .arg(&generated)
            .args([
                "-alias",
                alias,
                "-keyalg",
                "RSA",
                "-keysize",
                "2048",
                "-validity",
                "10000",
                "-storepass",
                password,
                "-keypass",
                password,
                "-dname",
                "CN=AAB Installer, OU=Tools, O=AAB Installer, L=Local, ST=Local, C=US",
                "-noprompt",
            ]);
        process::run(command, "无法生成调试签名", cancel, &[password], |_| {})?;
        fs::rename(generated, &keystore)?;
    }
    Ok(Signing {
        keystore: Some(keystore),
        credentials: Credentials {
            alias: alias.into(),
            password: Some(password.into()),
            key_password: None,
        },
    })
}

pub fn clean_temporary_files() -> Result<usize> {
    let mut removed = 0;
    for entry in fs::read_dir(env::temp_dir())? {
        let Ok(entry) = entry else { continue };
        if !entry.file_name().to_string_lossy().starts_with(TEMP_PREFIX)
            || !entry.file_type().is_ok_and(|kind| kind.is_dir())
        {
            continue;
        }
        let path = entry.path();
        let Ok(lease) = OpenOptions::new()
            .read(true)
            .write(true)
            .open(path.join(LEASE))
        else {
            continue;
        };
        if fs2::FileExt::try_lock_exclusive(&lease).is_err() {
            continue;
        }
        #[cfg(windows)]
        drop(lease);
        if fs::remove_dir_all(&path).is_ok() {
            removed += 1;
        }
        #[cfg(not(windows))]
        drop(lease);
    }
    Ok(removed)
}
