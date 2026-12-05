use std::{path::Path, process::Command, time::Duration};

use anyhow::{Context, Result, ensure};
use serde::Serialize;

use crate::{
    process::{self, Cancellation},
    settings::Signing,
};

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Comparison {
    Match,
    Mismatch,
    Unsigned,
}

pub fn compare(
    aab: &Path,
    signing: &Signing,
    keytool: &Path,
    jarsigner: &Path,
    cancel: &Cancellation,
) -> Result<Comparison> {
    let keystore = signing.validate()?;
    let password = signing.credentials.password.as_deref().unwrap_or_default();
    let mut list = jdk_command(keytool);
    list.args(["-list", "-v", "-keystore"])
        .arg(keystore)
        .arg("-alias")
        .arg(&signing.credentials.alias)
        .args(["-storepass:env", "AAB_INSTALLER_STORE_PASSWORD"])
        .env("AAB_INSTALLER_STORE_PASSWORD", password);
    let entry = capture(list, "无法读取 Keystore 中所选别名", cancel, &[password])?;
    ensure!(
        entry
            .lines()
            .any(|line| line.trim() == "Entry type: PrivateKeyEntry"),
        "所选别名不含签名私钥"
    );
    let selected = leaf_fingerprint(&entry).context("无法读取 Keystore 证书的 SHA-256 指纹")?;

    let mut verify = jdk_command(jarsigner);
    verify.arg("-verify").arg(aab);
    let verification = capture(verify, "AAB 签名验证失败", cancel, &[])?;
    if verification
        .lines()
        .any(|line| line.trim() == "jar is unsigned.")
    {
        return Ok(Comparison::Unsigned);
    }
    ensure!(
        verification
            .lines()
            .any(|line| line.trim() == "jar verified.")
            && !verification.contains("This jar contains unsigned entries"),
        "AAB 的签名无法覆盖整个文件"
    );

    let mut print = jdk_command(keytool);
    print.args(["-printcert", "-jarfile"]).arg(aab);
    let certificate = capture(print, "无法读取 AAB 的签名证书", cancel, &[])?;
    compare_signers(&certificate, &selected)
}

/// Lists the aliases that can sign, i.e. entries holding a private key.
/// Trusted certificate entries are skipped because jarsigner cannot use them.
pub fn list_aliases(
    keystore: &Path,
    password: &str,
    keytool: &Path,
    cancel: &Cancellation,
) -> Result<Vec<String>> {
    let mut list = jdk_command(keytool);
    // Verbose output puts each alias on its own line; the short format is
    // comma-separated and breaks on aliases that contain commas.
    list.args(["-list", "-v", "-keystore"])
        .arg(keystore)
        .args(["-storepass:env", "AAB_INSTALLER_STORE_PASSWORD"])
        .env("AAB_INSTALLER_STORE_PASSWORD", password);
    let output = capture(list, "无法读取 Keystore，请检查密码", cancel, &[password])?;
    Ok(private_key_aliases(&output))
}

fn private_key_aliases(output: &str) -> Vec<String> {
    let mut aliases = Vec::new();
    let mut current = None;
    for line in output.lines().map(str::trim) {
        if let Some(alias) = line.strip_prefix("Alias name:") {
            current = Some(alias.trim().to_owned());
        } else if line == "Entry type: PrivateKeyEntry" {
            aliases.extend(current.take());
        }
    }
    aliases
}

fn compare_signers(output: &str, selected: &str) -> Result<Comparison> {
    let mut fingerprints = output
        .split("Signer #")
        .skip(1)
        .map(|signer| leaf_fingerprint(signer).context("无法读取 AAB 签名者的 SHA-256 指纹"));
    let first = fingerprints.next().context("AAB 中没有签名者证书")??;
    let mut matched = first == selected;
    for fingerprint in fingerprints {
        matched &= fingerprint? == selected;
    }
    Ok(if matched {
        Comparison::Match
    } else {
        Comparison::Mismatch
    })
}

fn leaf_fingerprint(section: &str) -> Option<String> {
    section
        .lines()
        .map(str::trim)
        .take_while(|line| *line != "Certificate #2:" && *line != "Certificate[2]:")
        .find_map(|line| {
            let (label, value) = line.split_once(':')?;
            if label != "SHA256" && label != "SHA-256" {
                return None;
            }
            let fingerprint: String = value.trim().chars().filter(|&c| c != ':').collect();
            (fingerprint.len() == 64 && fingerprint.bytes().all(|byte| byte.is_ascii_hexdigit()))
                .then(|| fingerprint.to_ascii_uppercase())
        })
}

fn jdk_command(path: &Path) -> Command {
    let mut command = process::command(path);
    command.args([
        "-J-Duser.language=en",
        "-J-Duser.country=US",
        "-J-Dfile.encoding=UTF-8",
    ]);
    command
}

fn capture(
    command: Command,
    label: &str,
    cancel: &Cancellation,
    secrets: &[&str],
) -> Result<String> {
    process::capture_stdout_with(command, label, Duration::from_secs(60), cancel, secrets)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_only_private_key_aliases() {
        let output = "\
Keystore type: PKCS12
Your keystore contains 3 entries

Alias name: upload
Creation date: Dec 4, 2026
Entry type: PrivateKeyEntry
Certificate chain length: 1
*******************************************

Alias name: ca, root
Creation date: Dec 4, 2026
Entry type: trustedCertEntry
*******************************************

Alias name: release key
Entry type: PrivateKeyEntry
";
        assert_eq!(private_key_aliases(output), ["upload", "release key"]);
    }

    #[test]
    fn compares_the_leaf_of_every_signer() -> Result<()> {
        let selected = "A".repeat(64);
        let other = "B".repeat(64);
        let first = format!(
            "Signer #1:\nCertificate #1:\n SHA256: {selected}\nCertificate #2:\n SHA256: {other}\n"
        );
        assert!(matches!(
            compare_signers(&first, &selected)?,
            Comparison::Match
        ));
        let multiple = format!("{first}Signer #2:\nCertificate #1:\n SHA256: {other}\n");
        assert!(matches!(
            compare_signers(&multiple, &selected)?,
            Comparison::Mismatch
        ));
        Ok(())
    }
}
