use std::{
    collections::BTreeMap,
    env,
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SigningMode {
    #[default]
    Custom,
    Debug,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Credentials {
    pub alias: String,
    pub password: Option<String>,
    pub key_password: Option<String>,
}

impl Credentials {
    pub fn key_password(&self) -> &str {
        self.key_password
            .as_deref()
            .or(self.password.as_deref())
            .unwrap_or_default()
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Signing {
    pub keystore: Option<PathBuf>,
    pub credentials: Credentials,
}

impl Signing {
    pub fn validate(&self) -> Result<&Path> {
        let Some(path) = &self.keystore else {
            bail!("请选择 Keystore 文件")
        };
        if !path.is_file() {
            bail!("找不到所选 Keystore，请重新选择");
        }
        if self.credentials.alias.trim().is_empty() {
            bail!("请输入 Keystore 别名");
        }
        if self
            .credentials
            .password
            .as_deref()
            .unwrap_or_default()
            .is_empty()
        {
            bail!("请输入 Keystore 密码");
        }
        if self.credentials.key_password().is_empty() {
            bail!("请输入别名私钥密码");
        }
        Ok(path)
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub theme_mode: Appearance,
    pub signing_mode: SigningMode,
    pub log_directory: Option<PathBuf>,
    keystore_path: Option<PathBuf>,
    #[serde(flatten)]
    credentials: Credentials,
    signing_configs: BTreeMap<String, Credentials>,
    package_signing_configs: BTreeMap<String, Signing>,
}

impl Settings {
    pub fn signing(&self) -> Signing {
        let mut credentials = self.credentials.clone();
        if self.keystore_path.is_none() && credentials.alias == "aab-installer" {
            credentials.alias.clear();
        }
        Signing {
            keystore: self.keystore_path.clone(),
            credentials,
        }
    }

    pub fn credentials_for(&self, path: &Path) -> Result<Credentials> {
        let hash = fingerprint(path)?;
        Ok(self
            .signing_configs
            .get(&hash)
            .or_else(|| self.signing_configs.get(&*path.to_string_lossy()))
            .cloned()
            .or_else(|| {
                (self.keystore_path.as_deref() == Some(path)).then(|| self.credentials.clone())
            })
            .unwrap_or_default())
    }

    pub fn signing_for_package(&self, package: &str) -> Option<Signing> {
        self.package_signing_configs.get(package).cloned()
    }

    pub fn save_signing(&mut self, signing: Signing, package: Option<&str>) -> Result<()> {
        let path = signing.validate()?;
        self.signing_configs
            .insert(fingerprint(path)?, signing.credentials.clone());
        if let Some(package) = package.filter(|package| !package.is_empty()) {
            self.package_signing_configs
                .insert(package.to_owned(), signing.clone());
        }
        self.signing_mode = SigningMode::Custom;
        self.keystore_path = signing.keystore;
        self.credentials = signing.credentials;
        Ok(())
    }

    pub fn log_directory(&self) -> PathBuf {
        self.log_directory
            .clone()
            .unwrap_or_else(|| data_dir().join("logs"))
    }
}

pub fn user_dir() -> PathBuf {
    let name = if cfg!(windows) { "APPDATA" } else { "HOME" };
    env::var_os(name)
        .map(PathBuf::from)
        .unwrap_or_else(env::temp_dir)
}

pub fn data_dir() -> PathBuf {
    if cfg!(windows) {
        user_dir().join("AAB Installer")
    } else {
        user_dir().join("Library/Application Support/AAB Installer")
    }
}

pub fn load() -> Result<Settings> {
    load_in(&data_dir())
}

fn load_in(directory: &Path) -> Result<Settings> {
    let bytes = match fs::read(directory.join("settings.json")) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Settings::default()),
        Err(error) => return Err(error).context("读取设置失败"),
    };
    serde_json::from_slice(&bytes).context("无法解析设置")
}

pub fn update(change: impl FnOnce(&mut Settings) -> Result<()>) -> Result<Settings> {
    update_in(&data_dir(), change).context("无法保存设置")
}

fn update_in(
    directory: &Path,
    change: impl FnOnce(&mut Settings) -> Result<()>,
) -> Result<Settings> {
    fs::create_dir_all(directory)?;
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(directory.join("settings.lock"))?;
    fs2::FileExt::lock_exclusive(&lock)?;
    let mut settings = load_in(directory)?;
    change(&mut settings)?;
    let mut file = tempfile::NamedTempFile::new_in(directory)?;
    serde_json::to_writer_pretty(&mut file, &settings)?;
    file.flush()?;
    file.as_file().sync_all()?;
    file.persist(directory.join("settings.json"))?;
    Ok(settings)
}

fn fingerprint(path: &Path) -> Result<String> {
    let mut file = File::open(path).context("无法读取 Keystore")?;
    let mut digest = Sha256::new();
    io::copy(&mut file, &mut digest).context("无法计算 Keystore 指纹")?;
    Ok(format!("{:x}", digest.finalize()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restores_the_signing_config_saved_for_each_package() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let keystore = directory.path().join("release.jks");
        fs::write(&keystore, b"fixture")?;
        for (package, alias) in [
            ("com.example.first", "first"),
            ("com.example.second", "second"),
        ] {
            update_in(directory.path(), |settings| {
                settings.save_signing(
                    Signing {
                        keystore: Some(keystore.clone()),
                        credentials: Credentials {
                            alias: alias.into(),
                            password: Some("test-store-password".into()),
                            key_password: Some("test-key-password".into()),
                        },
                    },
                    Some(package),
                )
            })?;
        }
        let settings = load_in(directory.path())?;
        let first = settings
            .signing_for_package("com.example.first")
            .context("missing first profile")?;
        assert_eq!(first.keystore.as_deref(), Some(keystore.as_path()));
        assert_eq!(first.credentials.alias, "first");
        assert_eq!(first.credentials.key_password(), "test-key-password");
        assert_eq!(
            settings
                .signing_for_package("com.example.second")
                .unwrap()
                .credentials
                .alias,
            "second"
        );
        assert!(settings.signing_for_package("com.example.third").is_none());
        Ok(())
    }

    #[test]
    fn loads_saved_profiles_after_a_keystore_is_moved() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let keystore = directory.path().join("moved.jks");
        fs::write(&keystore, b"a keystore")?;
        let settings_path = directory.path().join("settings.json");
        fs::write(
            &settings_path,
            serde_json::to_vec(&serde_json::json!({
                "themeMode": "dark", "signingMode": "debug",
                "keystorePath": "old.jks", "alias": "legacy-alias", "password": "legacy",
                "signingConfigs": {
                    fingerprint(&keystore)?: { "alias": "release", "password": "fixture" }
                }
            }))?,
        )?;
        let config = update_in(directory.path(), |settings| {
            settings.theme_mode = Appearance::Light;
            Ok(())
        })?;
        assert_eq!(config.signing().credentials.key_password(), "legacy");
        let credentials = load_in(directory.path())?.credentials_for(&keystore)?;
        assert_eq!(credentials.alias, "release");
        assert_eq!(credentials.key_password(), "fixture");
        Ok(())
    }
}
