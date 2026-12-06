use std::{path::Path, process::Command, time::Duration};

use anyhow::{Context, Result, ensure};
use serde::Serialize;

use crate::{
    aab,
    process::{self, Cancellation},
    settings::Signing,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
    Match,
    Mismatch,
    Unsigned,
}

/// The identifying fields of a leaf certificate as printed by keytool.
/// Only the fingerprint decides a match; the owner helps users tell keys apart.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Certificate {
    pub owner: Option<String>,
    /// Upper-case hex without separators.
    pub sha256: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Comparison {
    pub verdict: Verdict,
    pub keystore: Certificate,
    /// One leaf certificate per AAB signer; empty when the AAB is unsigned.
    pub bundle: Vec<Certificate>,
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
    let alias = signing.credentials.alias.as_str();
    let likely_signed = aab::has_signature_block(aab);

    // Run independent JVM invocations concurrently and abort siblings if the
    // keystore lookup or jarsigner verification fails early.
    let scope_cancel = cancel.child();
    let (keystore_result, verify_result, signers_result) = std::thread::scope(|scope| {
        let keystore_task = scope.spawn(|| {
            let mut list = jdk_command(keytool);
            list.args(["-list", "-v", "-keystore"])
                .arg(keystore)
                .arg("-alias")
                .arg(alias)
                .args(["-storepass:env", "AAB_INSTALLER_STORE_PASSWORD"])
                .env("AAB_INSTALLER_STORE_PASSWORD", password);
            let result = capture(
                list,
                "无法读取 Keystore 中所选别名",
                &scope_cancel,
                &[password],
            )
            .and_then(|entry| {
                ensure!(
                    entry
                        .lines()
                        .any(|line| line.trim() == "Entry type: PrivateKeyEntry"),
                    "所选别名不含签名私钥"
                );
                leaf_certificate(&entry).context("无法读取 Keystore 证书的 SHA-256 指纹")
            });
            if result.is_err() {
                scope_cancel.request();
            }
            result
        });

        let verify_task = scope.spawn(|| {
            let mut verify = jdk_command(jarsigner);
            verify.arg("-verify").arg(aab);
            let result = capture(verify, "AAB 签名验证失败", &scope_cancel, &[]);
            if result.is_err() {
                scope_cancel.request();
            }
            result
        });

        let signers_task = likely_signed
            .then(|| scope.spawn(|| bundle_signers(aab, keytool, &scope_cancel)));

        let keystore_result = keystore_task
            .join()
            .unwrap_or_else(|_| Err(anyhow::anyhow!("读取 Keystore 证书任务异常中止")));
        let verify_result = verify_task
            .join()
            .unwrap_or_else(|_| Err(anyhow::anyhow!("AAB 签名验证任务异常中止")));
        let signers_result = signers_task.map(|task| {
            task.join()
                .unwrap_or_else(|_| Err(anyhow::anyhow!("读取 AAB 签名证书任务异常中止")))
        });
        (keystore_result, verify_result, signers_result)
    });

    cancel.check()?;
    let selected = keystore_result?;
    let verification = verify_result?;
    if verification
        .lines()
        .any(|line| line.trim() == "jar is unsigned.")
    {
        return Ok(Comparison {
            verdict: Verdict::Unsigned,
            keystore: selected,
            bundle: Vec::new(),
        });
    }
    ensure!(
        verification
            .lines()
            .any(|line| line.trim() == "jar verified.")
            && !verification.contains("This jar contains unsigned entries"),
        "AAB 的签名无法覆盖整个文件"
    );

    let bundle = match signers_result {
        Some(result) => result?,
        None => bundle_signers(aab, keytool, cancel)?,
    };
    let verdict = if bundle.iter().all(|signer| signer.sha256 == selected.sha256) {
        Verdict::Match
    } else {
        Verdict::Mismatch
    };
    Ok(Comparison {
        verdict,
        keystore: selected,
        bundle,
    })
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

/// Leaf certificate of every AAB signer, without verifying the signature.
pub fn bundle_signers(
    aab: &Path,
    keytool: &Path,
    cancel: &Cancellation,
) -> Result<Vec<Certificate>> {
    let mut print = jdk_command(keytool);
    print.args(["-printcert", "-jarfile"]).arg(aab);
    signer_certificates(&capture(print, "无法读取 AAB 的签名证书", cancel, &[])?)
}

fn signer_certificates(output: &str) -> Result<Vec<Certificate>> {
    let signers = output
        .split("Signer #")
        .skip(1)
        .map(|signer| leaf_certificate(signer).context("无法读取 AAB 签名者的 SHA-256 指纹"))
        .collect::<Result<Vec<_>>>()?;
    ensure!(!signers.is_empty(), "AAB 中没有签名者证书");
    Ok(signers)
}

/// Parses the first certificate of a chain. keytool prints the chain leaf
/// first, so everything before the second certificate header belongs to it.
fn leaf_certificate(section: &str) -> Option<Certificate> {
    let mut owner = None;
    let mut sha256 = None;
    for line in section
        .lines()
        .map(str::trim)
        .take_while(|line| *line != "Certificate #2:" && *line != "Certificate[2]:")
    {
        let Some((label, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim();
        match label {
            "Owner" => {
                owner.get_or_insert_with(|| value.to_owned());
            }
            "SHA256" | "SHA-256" => {
                let hex: String = value.chars().filter(|&c| c != ':').collect();
                if hex.len() == 64 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                    sha256.get_or_insert(hex.to_ascii_uppercase());
                }
            }
            _ => {}
        }
    }
    Some(Certificate {
        owner,
        sha256: sha256?,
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

    fn hex(digit: char) -> String {
        std::iter::repeat_n(digit, 64).collect()
    }

    fn colon_hex(digit: char) -> String {
        vec![format!("{digit}{digit}"); 32].join(":")
    }

    #[test]
    fn parses_leaf_certificate_details() {
        let entry = format!(
            "Alias name: upload\n\
             Entry type: PrivateKeyEntry\n\
             Certificate[1]:\n\
             Owner: CN=Upload, O=Example\n\
             Issuer: CN=Example CA\n\
             Serial number: 1\n\
             Valid from: Mon Jan 01 00:00:00 UTC 2024 until: Fri Jan 01 00:00:00 UTC 2049\n\
             \t SHA256: {}\n\
             Certificate[2]:\n\
             Owner: CN=Example CA\n\
             \t SHA256: {}\n",
            colon_hex('a'),
            colon_hex('b'),
        );
        assert_eq!(
            leaf_certificate(&entry),
            Some(Certificate {
                owner: Some("CN=Upload, O=Example".into()),
                sha256: hex('A'),
            })
        );
    }

    #[test]
    fn reads_the_leaf_of_every_signer() -> Result<()> {
        let output = format!(
            "Signer #1:\nCertificate #1:\nOwner: CN=One\n SHA256: {}\nCertificate #2:\n SHA256: {}\n\
             Signer #2:\nCertificate #1:\nOwner: CN=Two\n SHA256: {}\n",
            hex('A'),
            hex('C'),
            hex('B'),
        );
        let signers = signer_certificates(&output)?;
        assert_eq!(signers.len(), 2);
        assert_eq!(signers[0].owner.as_deref(), Some("CN=One"));
        assert_eq!(signers[0].sha256, hex('A'));
        assert_eq!(signers[1].sha256, hex('B'));
        assert!(signer_certificates("no signers").is_err());
        Ok(())
    }
}
