//! Pre-submission checks for Google Play.
//!
//! Each check is a pure function over data extracted from the bundle so the
//! policy logic can be unit-tested without real AABs. Thresholds encode Play
//! policy as of December 2026; update them when Play raises the bar.

use std::{
    collections::BTreeSet,
    fs::File,
    io::{BufReader, Read},
    path::Path,
};

use anyhow::{Context, Result};
use serde::Serialize;
use zip::ZipArchive;

use crate::{
    aab::{self, ManifestNode},
    process::Cancellation,
    signature::{self, Certificate},
};

/// New apps and updates must target Android 16 since 2026-08-31.
const MIN_TARGET_SDK: u32 = 36;
/// From 2027-02, each of optimization, obfuscation and shrinking must reach 25%.
const MIN_R8_COVERAGE: f64 = 25.0;
/// The R8 rule applies only to apps whose DEX exceeds 10 MB (games: 50 MB).
/// Play does not say whether MB means 10^6 or 2^20; the smaller bound errs
/// on the side of reporting the rule as applicable.
const R8_DEX_THRESHOLD: u64 = 10_000_000;
/// From 2027-02-01, 64-bit native libraries must support 16 KB pages.
const PAGE_16K: u64 = 16 * 1024;
const R8_METADATA: &str = "BUNDLE-METADATA/com.android.tools/r8.json";
/// Billing Library 7 and older can no longer publish since 2026-11-01
/// (deadline 2026-08-31 plus the extension window).
const MIN_BILLING_MAJOR: u32 = 8;
/// Play Console reads the library version from this manifest meta-data.
const BILLING_META_DATA: &str = "com.google.android.play.billingclient.version";
/// Written by the billing AAR into the bundle root; a fallback source.
const BILLING_PROPERTIES: &str = "base/root/billing.properties";
/// Program headers of a sane shared library fit well within this.
const MAX_ELF_HEADER: u64 = 1024 * 1024;
const MAX_R8_SIZE: u64 = 16 * 1024 * 1024;
const MAX_BILLING_PROPERTIES_SIZE: u64 = 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Pass,
    Warn,
    Fail,
    Info,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Metric {
    label: &'static str,
    value: f64,
    threshold: f64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    label: String,
    detail: String,
    status: Status,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Check {
    id: &'static str,
    title: &'static str,
    status: Status,
    summary: String,
    metrics: Vec<Metric>,
    items: Vec<Item>,
}

impl Check {
    fn new(
        id: &'static str,
        title: &'static str,
        status: Status,
        summary: impl Into<String>,
    ) -> Self {
        Self {
            id,
            title,
            status,
            summary: summary.into(),
            metrics: Vec::new(),
            items: Vec::new(),
        }
    }

    fn with_items(mut self, items: Vec<Item>) -> Self {
        self.items = items;
        self
    }
}

fn item(label: impl Into<String>, detail: impl Into<String>, status: Status) -> Item {
    Item {
        label: label.into(),
        detail: detail.into(),
        status,
    }
}

#[derive(Debug, Serialize)]
pub struct Report {
    checks: Vec<Check>,
}

/// A native library inside the bundle and, for 64-bit ABIs, the smallest
/// alignment of its loadable segments (`None` when the ELF is unreadable).
struct NativeLibrary {
    path: String,
    abi: String,
    alignment: Option<u64>,
}

pub fn audit(path: &Path, keytool: Option<&Path>, cancel: &Cancellation) -> Result<Report> {
    cancel.check()?;
    let file = File::open(path).context("无法打开 AAB 文件")?;
    let mut archive =
        ZipArchive::new(BufReader::new(file)).context("文件不是有效的 ZIP/AAB 文件")?;

    // Inspect in-memory central directory names first so we can launch keytool
    // in parallel with ZIP decompression and ELF alignment checks.
    let signed = (0..archive.len())
        .filter_map(|index| archive.name_for_index(index))
        .any(aab::is_signature_block);

    let (manifest, dex_bytes, libraries, r8, billing_properties, signers) =
        std::thread::scope(|scope| -> Result<_> {
            let signer_task = if signed {
                keytool.map(|keytool| {
                    scope.spawn(move || signature::bundle_signers(path, keytool, cancel))
                })
            } else {
                None
            };

            let manifest = aab::read_manifest_tree(&aab::read_manifest_bytes(&mut archive)?)
                .context("无法解析 AndroidManifest.xml")?;

            let mut dex_bytes = 0;
            let mut libraries = Vec::new();
            for index in 0..archive.len() {
                cancel.check()?;
                // Opening an entry seeks to its local header. Only open entries whose
                // sizes or contents are part of the report.
                let name = archive.name_for_index(index).context("找不到 AAB 条目")?;
                if is_dex(name) {
                    dex_bytes += archive.by_index_raw(index)?.size();
                } else if let Some(abi) = native_abi(name) {
                    let path = name.to_owned();
                    let abi = abi.to_owned();
                    let alignment = if is_64_bit(&abi) {
                        elf_load_alignment(archive.by_index(index)?)
                    } else {
                        None
                    };
                    libraries.push(NativeLibrary {
                        path,
                        abi,
                        alignment,
                    });
                }
            }
            let r8 = read_optional_entry(&mut archive, R8_METADATA, MAX_R8_SIZE, "r8.json")?;
            let billing_properties = read_optional_entry(
                &mut archive,
                BILLING_PROPERTIES,
                MAX_BILLING_PROPERTIES_SIZE,
                "billing.properties",
            )?
            .map(|bytes| String::from_utf8(bytes).context("无法读取 billing.properties"))
            .transpose()?;

            let signers = if !signed {
                Ok(None)
            } else if let Some(task) = signer_task {
                match task.join() {
                    Ok(result) => result.map(Some),
                    Err(_) => Err(anyhow::anyhow!("读取签名证书任务异常中止")),
                }
            } else {
                Err(anyhow::anyhow!("未找到 keytool，无法读取签名证书"))
            };

            Ok((manifest, dex_bytes, libraries, r8, billing_properties, signers))
        })?;
    cancel.check()?;

    let mut checks = vec![
        target_sdk_check(&manifest),
        debuggable_check(&manifest),
        signer_check(signers),
        abi_check(&libraries),
        page_size_check(&libraries),
        r8_check(r8.as_deref(), dex_bytes),
        {
            let (version, declared) = billing_version(&manifest, billing_properties.as_deref());
            billing_check(version, declared)
        },
    ];
    checks.extend(permission_checks(&manifest));
    Ok(Report { checks })
}

fn read_optional_entry<R: Read + std::io::Seek>(
    archive: &mut ZipArchive<R>,
    entry_name: &str,
    max_size: u64,
    label: &str,
) -> Result<Option<Vec<u8>>> {
    match archive.by_name(entry_name) {
        Ok(entry) => {
            let mut bytes = Vec::new();
            entry
                .take(max_size + 1)
                .read_to_end(&mut bytes)
                .with_context(|| format!("无法读取 {label}"))?;
            anyhow::ensure!(bytes.len() as u64 <= max_size, "{label} 过大");
            Ok(Some(bytes))
        }
        Err(zip::result::ZipError::FileNotFound) => Ok(None),
        Err(error) => Err(error).with_context(|| format!("无法读取 {label}")),
    }
}

fn is_dex(name: &str) -> bool {
    // `<module>/dex/classesN.dex`
    name.split('/').nth(1) == Some("dex") && name.ends_with(".dex")
}

/// `<module>/lib/<abi>/<name>.so` → `<abi>`.
fn native_abi(name: &str) -> Option<&str> {
    let mut parts = name.split('/');
    let (_, lib, abi, file) = (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
    (lib == "lib" && parts.next().is_none() && file.ends_with(".so")).then_some(abi)
}

fn is_64_bit(abi: &str) -> bool {
    matches!(abi, "arm64-v8a" | "x86_64")
}

/// Smallest `p_align` among PT_LOAD segments of a little-endian ELF64 file.
fn elf_load_alignment(mut reader: impl Read) -> Option<u64> {
    let mut header = vec![0; 64];
    reader.read_exact(&mut header).ok()?;
    if &header[..4] != b"\x7fELF" || header[4] != 2 || header[5] != 1 {
        return None;
    }
    let phoff = u64_le(&header, 0x20)?;
    let entry_size = u64::from(u16_le(&header, 0x36)?);
    let count = u64::from(u16_le(&header, 0x38)?);
    let end = phoff.checked_add(entry_size.checked_mul(count)?)?;
    if entry_size < 56 || end > MAX_ELF_HEADER {
        return None;
    }
    let mut bytes = header;
    bytes.resize(end.max(64) as usize, 0);
    reader.read_exact(&mut bytes[64..]).ok()?;
    load_alignment(&bytes, phoff as usize, entry_size as usize, count as usize)
}

fn load_alignment(bytes: &[u8], phoff: usize, entry_size: usize, count: usize) -> Option<u64> {
    const PT_LOAD: u32 = 1;
    (0..count)
        .filter_map(|index| {
            let entry = bytes.get(phoff + index * entry_size..)?;
            (u32_le(entry, 0)? == PT_LOAD).then(|| u64_le(entry, 0x30))?
        })
        .min()
}

fn u16_le(bytes: &[u8], offset: usize) -> Option<u16> {
    Some(u16::from_le_bytes(
        bytes.get(offset..offset + 2)?.try_into().ok()?,
    ))
}

fn u32_le(bytes: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        bytes.get(offset..offset + 4)?.try_into().ok()?,
    ))
}

fn u64_le(bytes: &[u8], offset: usize) -> Option<u64> {
    Some(u64::from_le_bytes(
        bytes.get(offset..offset + 8)?.try_into().ok()?,
    ))
}

fn target_sdk_check(manifest: &ManifestNode) -> Check {
    let sdk = manifest.children_named("uses-sdk").next();
    let target = sdk.and_then(|sdk| sdk.attribute("targetSdkVersion"));
    let min = sdk
        .and_then(|sdk| sdk.attribute("minSdkVersion"))
        .unwrap_or("未声明");
    let title = "目标 API 级别";
    match target.map(|value| (value, value.parse::<u32>())) {
        None => Check::new("target-sdk", title, Status::Fail, "未声明 targetSdkVersion"),
        Some((value, Err(_))) => Check::new(
            "target-sdk",
            title,
            Status::Fail,
            format!("targetSdk {value} 是预览版，Play 不接受"),
        ),
        Some((_, Ok(target))) if target < MIN_TARGET_SDK => Check::new(
            "target-sdk",
            title,
            Status::Fail,
            format!("targetSdk {target}，Play 要求不低于 {MIN_TARGET_SDK}（minSdk {min}）"),
        ),
        Some((_, Ok(target))) => Check::new(
            "target-sdk",
            title,
            Status::Pass,
            format!("targetSdk {target}，minSdk {min}"),
        ),
    }
}

fn debuggable_check(manifest: &ManifestNode) -> Check {
    let application = manifest.children_named("application").next();
    let flagged: Vec<_> = ["debuggable", "testOnly"]
        .into_iter()
        .filter(|name| application.and_then(|app| app.attribute(name)) == Some("true"))
        .collect();
    if flagged.is_empty() {
        Check::new(
            "debuggable",
            "发布构建",
            Status::Pass,
            "未开启 debuggable 或 testOnly",
        )
    } else {
        Check::new(
            "debuggable",
            "发布构建",
            Status::Fail,
            format!("application 开启了 {}，Play 会拒收", flagged.join("、")),
        )
    }
}

fn signer_check(signers: Result<Option<Vec<Certificate>>>) -> Check {
    let title = "上传签名";
    let signers = match signers {
        Ok(None) => {
            return Check::new(
                "signer",
                title,
                Status::Warn,
                "AAB 未签名，上传前需用上传密钥签名",
            );
        }
        Ok(Some(signers)) => signers,
        Err(error) => return Check::new("signer", title, Status::Warn, format!("{error:#}")),
    };
    let items: Vec<_> = signers
        .iter()
        .map(|signer| {
            let owner = signer.owner.clone().unwrap_or_else(|| "—".into());
            let debug = owner.contains("CN=Android Debug");
            item(
                owner,
                if debug { "Android 调试证书" } else { "" },
                if debug { Status::Fail } else { Status::Pass },
            )
        })
        .collect();
    if items.iter().any(|item| item.status == Status::Fail) {
        Check::new(
            "signer",
            title,
            Status::Fail,
            "使用了 Android 调试证书签名，Play 会拒收",
        )
        .with_items(items)
    } else {
        let summary = items
            .first()
            .map(|item| item.label.clone())
            .unwrap_or_default();
        Check::new("signer", title, Status::Pass, summary).with_items(items)
    }
}

fn abi_check(libraries: &[NativeLibrary]) -> Check {
    let title = "64 位支持";
    if libraries.is_empty() {
        return Check::new("abi", title, Status::Pass, "不含原生库");
    }
    let abis: BTreeSet<&str> = libraries
        .iter()
        .map(|library| library.abi.as_str())
        .collect();
    let missing: Vec<_> = [
        ("armeabi-v7a", "arm64-v8a"),
        ("armeabi", "arm64-v8a"),
        ("x86", "x86_64"),
    ]
    .into_iter()
    .filter(|(bits32, bits64)| abis.contains(bits32) && !abis.contains(bits64))
    .map(|(bits32, bits64)| item(bits64, format!("有 {bits32} 但缺少 {bits64}"), Status::Fail))
    .collect();
    let listed = abis.iter().copied().collect::<Vec<_>>().join("、");
    if missing.is_empty() {
        Check::new("abi", title, Status::Pass, listed)
    } else {
        Check::new(
            "abi",
            title,
            Status::Fail,
            format!("缺少 64 位库（现有 {listed}）"),
        )
        .with_items(missing)
    }
}

fn page_size_check(libraries: &[NativeLibrary]) -> Check {
    let title = "16 KB 页大小";
    let libraries: Vec<_> = libraries
        .iter()
        .filter(|library| is_64_bit(&library.abi))
        .collect();
    if libraries.is_empty() {
        return Check::new(
            "page-size",
            title,
            Status::Pass,
            "不含 64 位原生库，无需处理",
        );
    }
    let items: Vec<_> = libraries
        .iter()
        .filter(|library| !library.alignment.is_some_and(|align| align >= PAGE_16K))
        .map(|library| {
            let detail = match library.alignment {
                Some(align) if align >= 1024 && align % 1024 == 0 => {
                    format!("LOAD 段对齐 {} KB", align / 1024)
                }
                Some(align) => format!("LOAD 段对齐 {align} B"),
                None => "无法读取 ELF 头".into(),
            };
            item(library.path.clone(), detail, Status::Fail)
        })
        .collect();
    if items.is_empty() {
        Check::new(
            "page-size",
            title,
            Status::Pass,
            format!("{} 个 64 位库均已 16 KB 对齐", libraries.len()),
        )
    } else {
        Check::new(
            "page-size",
            title,
            Status::Fail,
            format!(
                "{} 个库未 16 KB 对齐，2027-02-01 起无法发布更新",
                items.len()
            ),
        )
        .with_items(items)
    }
}

fn r8_check(metadata: Option<&[u8]>, dex_bytes: u64) -> Check {
    let title = "R8 优化覆盖率";
    let applies = dex_bytes > R8_DEX_THRESHOLD;
    let size = format!("DEX 共 {:.1} MB", dex_bytes as f64 / 1_000_000.0);
    let scope = if applies {
        size
    } else {
        format!("{size}，未超过 10 MB，暂不受此要求约束")
    };
    let failing = if applies { Status::Fail } else { Status::Warn };
    let Some(r8) = metadata.and_then(parse_r8) else {
        return Check::new(
            "r8",
            title,
            failing,
            format!("未找到 R8 统计（需 AGP 8.10+ 并开启 minifyEnabled）。{scope}"),
        );
    };
    if r8
        .coverage
        .iter()
        .any(|value| !(0.0..=100.0).contains(value))
    {
        // Seen in real bundles: "no*" percentages below zero. The cause is
        // unknown (an R8 reporting bug or post-processing of the DEX), so the
        // numbers cannot predict what Play will show.
        let version = r8.version.as_deref().unwrap_or("未知");
        return Check::new(
            "r8",
            title,
            Status::Warn,
            format!(
                "R8 {version} 的统计数值超出 0–100%，无法判断，请以 Play Console 为准。{scope}"
            ),
        );
    }
    let [optimization, obfuscation, shrinking] = r8.coverage;
    let lowest = optimization.min(obfuscation).min(shrinking);
    let passed = lowest >= MIN_R8_COVERAGE;
    let status = if passed { Status::Pass } else { failing };
    let summary = if passed {
        format!(
            "最低 {lowest:.2}%，余量 {:.2} 个百分点。{scope}",
            lowest - MIN_R8_COVERAGE
        )
    } else {
        format!("最低 {lowest:.2}%，低于 {MIN_R8_COVERAGE}%。{scope}")
    };
    let items = r8
        .disabled
        .iter()
        .map(|(name, hint)| item(format!("R8 {name}未开启"), *hint, status))
        .collect();
    let mut check = Check::new("r8", title, status, summary).with_items(items);
    check.metrics = [
        ("优化", optimization),
        ("混淆", obfuscation),
        ("压缩", shrinking),
    ]
    .into_iter()
    .map(|(label, value)| Metric {
        label,
        value,
        threshold: MIN_R8_COVERAGE,
    })
    .collect();
    check
}

struct R8Metadata {
    /// `[optimization, obfuscation, shrinking]`, as Play reports them.
    coverage: [f64; 3],
    version: Option<String>,
    /// R8 passes switched off in `options`, with a fix hint.
    disabled: Vec<(&'static str, &'static str)>,
}

/// Play reports each coverage as 100 minus the matching `no*Percentage`
/// stat that R8 writes into the bundle.
fn parse_r8(bytes: &[u8]) -> Option<R8Metadata> {
    let json: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    let stats = json.get("stats")?;
    let coverage = |key: &str| Some(((100.0 - stats.get(key)?.as_f64()?) * 100.0).round() / 100.0);
    let options = json.get("options");
    let disabled = [
        (
            "isOptimizationsEnabled",
            "优化",
            "通常因为使用了含 -dontoptimize 的 proguard-android.txt，改用 proguard-android-optimize.txt",
        ),
        ("isObfuscationEnabled", "混淆", "检查是否配置了 -dontobfuscate"),
        ("isShrinkingEnabled", "压缩", "检查是否配置了 -dontshrink"),
    ]
    .into_iter()
    .filter(|(key, _, _)| {
        options.and_then(|options| options.get(key)?.as_bool()) == Some(false)
    })
    .map(|(_, name, hint)| (name, hint))
    .collect();
    Some(R8Metadata {
        coverage: [
            coverage("noOptimizationPercentage")?,
            coverage("noObfuscationPercentage")?,
            coverage("noShrinkingPercentage")?,
        ],
        version: json
            .get("version")
            .and_then(|version| version.as_str())
            .map(str::to_owned),
        disabled,
    })
}

/// Billing Library version and whether it is declared in the manifest,
/// which is where Play Console looks for it.
fn billing_version(manifest: &ManifestNode, properties: Option<&str>) -> (Option<String>, bool) {
    let declared = manifest
        .children_named("application")
        .flat_map(|application| application.children_named("meta-data"))
        .find(|meta| meta.attribute("name") == Some(BILLING_META_DATA))
        .and_then(|meta| meta.attribute("value"));
    if let Some(version) = declared {
        return (Some(version.to_owned()), true);
    }
    let from_properties = properties.and_then(|text| {
        let value = |key: &str| {
            text.lines()
                .find_map(|line| line.trim().strip_prefix(key)?.strip_prefix('='))
                .map(str::trim)
        };
        value("billing_client").or_else(|| value("version"))
    });
    (from_properties.map(str::to_owned), false)
}

fn billing_check(version: Option<String>, declared: bool) -> Check {
    let title = "Play 结算库";
    let Some(version) = version else {
        return Check::new("billing", title, Status::Info, "未集成 Google Play 结算库");
    };
    let major = version
        .split('.')
        .next()
        .and_then(|major| major.parse::<u32>().ok());
    let (status, mut summary) = match major {
        None => (Status::Warn, format!("无法识别版本号 {version}")),
        Some(major) if major < MIN_BILLING_MAJOR => (
            Status::Fail,
            format!("Billing {version}，2026-11-01 起须使用 {MIN_BILLING_MAJOR}.0 及以上才能发布"),
        ),
        Some(8) => (
            Status::Pass,
            format!("Billing {version}（8.x 可发布至 2027-08-31，之后须升级到 9）"),
        ),
        Some(_) => (Status::Pass, format!("Billing {version}")),
    };
    if declared {
        return Check::new("billing", title, status, summary);
    }
    summary.push_str(&format!(
        "；Manifest 缺少 {BILLING_META_DATA}，Play Console 无法识别版本"
    ));
    let status = if status == Status::Fail {
        Status::Fail
    } else {
        Status::Warn
    };
    Check::new("billing", title, status, summary)
}

/// Permissions that require a Play Console declaration form.
const DECLARED: &[(&str, &str)] = &[
    ("android.permission.READ_SMS", "短信和通话记录权限申报"),
    ("android.permission.SEND_SMS", "短信和通话记录权限申报"),
    ("android.permission.RECEIVE_SMS", "短信和通话记录权限申报"),
    ("android.permission.RECEIVE_MMS", "短信和通话记录权限申报"),
    (
        "android.permission.RECEIVE_WAP_PUSH",
        "短信和通话记录权限申报",
    ),
    ("android.permission.READ_CALL_LOG", "短信和通话记录权限申报"),
    (
        "android.permission.WRITE_CALL_LOG",
        "短信和通话记录权限申报",
    ),
    (
        "android.permission.PROCESS_OUTGOING_CALLS",
        "短信和通话记录权限申报",
    ),
    (
        "android.permission.ACCESS_BACKGROUND_LOCATION",
        "后台位置信息权限申报",
    ),
    (
        "android.permission.MANAGE_EXTERNAL_STORAGE",
        "所有文件访问权限申报",
    ),
    ("android.permission.QUERY_ALL_PACKAGES", "软件包可见性申报"),
    (
        "android.permission.REQUEST_INSTALL_PACKAGES",
        "REQUEST_INSTALL_PACKAGES 申报",
    ),
    ("android.permission.READ_MEDIA_IMAGES", "照片和视频权限申报"),
    ("android.permission.READ_MEDIA_VIDEO", "照片和视频权限申报"),
    (
        "android.permission.USE_FULL_SCREEN_INTENT",
        "全屏 intent 权限申报",
    ),
    ("android.permission.USE_EXACT_ALARM", "精确闹钟权限申报"),
];

/// Permissions whose data use must be disclosed in the Data safety form.
const DATA_SAFETY: &[&str] = &[
    "android.permission.ACCESS_FINE_LOCATION",
    "android.permission.ACCESS_COARSE_LOCATION",
    "android.permission.READ_CONTACTS",
    "android.permission.GET_ACCOUNTS",
    "android.permission.READ_CALENDAR",
    "android.permission.CAMERA",
    "android.permission.RECORD_AUDIO",
    "android.permission.READ_PHONE_STATE",
    "android.permission.READ_PHONE_NUMBERS",
    "android.permission.BODY_SENSORS",
    "android.permission.ACTIVITY_RECOGNITION",
    "com.google.android.gms.permission.AD_ID",
];

const FOREGROUND_SERVICE_PREFIX: &str = "android.permission.FOREGROUND_SERVICE_";

/// Services bound by these permissions need their own declaration.
const DECLARED_SERVICES: &[(&str, &str)] = &[
    (
        "android.permission.BIND_ACCESSIBILITY_SERVICE",
        "无障碍 API 申报",
    ),
    ("android.permission.BIND_VPN_SERVICE", "VpnService 申报"),
];

fn short(permission: &str) -> &str {
    permission.rsplit('.').next().unwrap_or(permission)
}

fn permission_checks(manifest: &ManifestNode) -> Vec<Check> {
    let permissions: BTreeSet<&str> = manifest
        .children
        .iter()
        .filter(|node| {
            matches!(
                node.name.as_str(),
                "uses-permission" | "uses-permission-sdk-23"
            )
        })
        .filter_map(|node| node.attribute("name"))
        .collect();
    let services: BTreeSet<&str> = manifest
        .children_named("application")
        .flat_map(|application| application.children_named("service"))
        .filter_map(|service| service.attribute("permission"))
        .collect();

    let mut declared: Vec<Item> = permissions
        .iter()
        .filter_map(|permission| {
            let form = DECLARED
                .iter()
                .find(|(name, _)| name == permission)
                .map(|(_, form)| (*form).to_owned())
                .or_else(|| {
                    permission
                        .starts_with(FOREGROUND_SERVICE_PREFIX)
                        .then(|| "前台服务权限申报".to_owned())
                })?;
            Some(item(short(permission), form, Status::Warn))
        })
        .collect();
    declared.extend(services.iter().filter_map(|permission| {
        let (_, form) = DECLARED_SERVICES
            .iter()
            .find(|(name, _)| name == permission)?;
        Some(item(short(permission), *form, Status::Warn))
    }));
    let declaration = if declared.is_empty() {
        Check::new(
            "permissions",
            "敏感权限申报",
            Status::Pass,
            "未使用需要申报的权限",
        )
    } else {
        Check::new(
            "permissions",
            "敏感权限申报",
            Status::Warn,
            format!(
                "{} 项需在 Play Console 提交申报，否则会被拒",
                declared.len()
            ),
        )
        .with_items(declared)
    };

    let disclosed: Vec<Item> = permissions
        .iter()
        .filter(|permission| DATA_SAFETY.contains(permission))
        .map(|permission| item(short(permission), "", Status::Info))
        .collect();
    let data_safety = Check::new(
        "data-safety",
        "数据安全表",
        Status::Info,
        if disclosed.is_empty() {
            "未发现常见的个人数据权限".to_owned()
        } else {
            format!("{} 项涉及个人数据，需在数据安全表如实填写", disclosed.len())
        },
    )
    .with_items(disclosed);

    let all = Check::new(
        "all-permissions",
        "全部权限",
        Status::Info,
        format!(
            "共 {} 项（合并后的 Manifest，无法区分来自哪个 SDK）",
            permissions.len()
        ),
    )
    .with_items(
        permissions
            .iter()
            .map(|permission| item(*permission, "", Status::Info))
            .collect(),
    );
    vec![declaration, data_safety, all]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(name: &str, attributes: &[(&str, &str)], children: Vec<ManifestNode>) -> ManifestNode {
        ManifestNode::new(name, attributes, children)
    }

    fn manifest(children: Vec<ManifestNode>) -> ManifestNode {
        node("manifest", &[("package", "com.example")], children)
    }

    fn permission(name: &str) -> ManifestNode {
        node("uses-permission", &[("name", name)], Vec::new())
    }

    /// The `stats` block of a real AGP 8.13 release bundle.
    const R8_SAMPLE: &str = r#"{"stats":{"noObfuscationPercentage":73.1,"noOptimizationPercentage":73.36,"noShrinkingPercentage":72.6}}"#;

    #[test]
    fn converts_r8_stats_into_play_coverage() {
        let metadata = parse_r8(R8_SAMPLE.as_bytes()).unwrap();
        assert_eq!(metadata.coverage, [26.64, 26.9, 27.4]);
        assert!(metadata.disabled.is_empty());
        assert!(parse_r8(b"{}").is_none());
    }

    #[test]
    fn grades_r8_coverage_by_dex_size() {
        let pass = r8_check(Some(R8_SAMPLE.as_bytes()), 20_000_000);
        assert_eq!(pass.status, Status::Pass);
        assert_eq!(pass.metrics.len(), 3);

        let low = br#"{"stats":{"noObfuscationPercentage":90,"noOptimizationPercentage":10,"noShrinkingPercentage":10}}"#;
        assert_eq!(r8_check(Some(low), 20_000_000).status, Status::Fail);
        assert_eq!(r8_check(Some(low), 5_000_000).status, Status::Warn);
        assert_eq!(r8_check(None, 20_000_000).status, Status::Fail);
        assert_eq!(r8_check(None, 5_000_000).status, Status::Warn);
    }

    #[test]
    fn explains_disabled_r8_optimization() {
        // Shape seen in a real AGP 8.13 bundle built with proguard-android.txt.
        let json = br#"{"options":{"isOptimizationsEnabled":false,"isObfuscationEnabled":true,"isShrinkingEnabled":true},
            "stats":{"noObfuscationPercentage":75.09,"noOptimizationPercentage":100.0,"noShrinkingPercentage":74.86}}"#;
        let check = r8_check(Some(json), 34_000_000);
        assert_eq!(check.status, Status::Fail);
        assert_eq!(check.items.len(), 1);
        assert!(
            check.items[0]
                .detail
                .contains("proguard-android-optimize.txt")
        );
    }

    #[test]
    fn distrusts_out_of_range_r8_stats() {
        // A real AGP 8.11 bundle reported negative "no*" percentages.
        let json = br#"{"version":"8.11.18","stats":{"noObfuscationPercentage":-49.17,"noOptimizationPercentage":-19.63,"noShrinkingPercentage":-49.48}}"#;
        let check = r8_check(Some(json), 25_000_000);
        assert_eq!(check.status, Status::Warn);
        assert!(check.metrics.is_empty());
        assert!(check.summary.contains("8.11.18"));
    }

    fn elf(alignments: &[(u32, u64)]) -> Vec<u8> {
        let mut bytes = vec![0; 64];
        bytes[..4].copy_from_slice(b"\x7fELF");
        bytes[4] = 2; // ELFCLASS64
        bytes[5] = 1; // little endian
        bytes[0x20..0x28].copy_from_slice(&64u64.to_le_bytes());
        bytes[0x36..0x38].copy_from_slice(&56u16.to_le_bytes());
        bytes[0x38..0x3a].copy_from_slice(&(alignments.len() as u16).to_le_bytes());
        for (kind, align) in alignments {
            let mut header = vec![0; 56];
            header[..4].copy_from_slice(&kind.to_le_bytes());
            header[0x30..0x38].copy_from_slice(&align.to_le_bytes());
            bytes.extend(header);
        }
        bytes
    }

    #[test]
    fn reads_the_smallest_load_alignment() {
        // PT_LOAD = 1, PT_DYNAMIC = 2 (ignored even with a small alignment).
        let aligned = elf(&[(1, 0x4000), (2, 8), (1, 0x10000)]);
        assert_eq!(elf_load_alignment(aligned.as_slice()), Some(0x4000));
        let legacy = elf(&[(1, 0x4000), (1, 0x1000)]);
        assert_eq!(elf_load_alignment(legacy.as_slice()), Some(0x1000));
        assert_eq!(
            elf_load_alignment(&b"not an elf file at all, definitely not"[..]),
            None
        );
    }

    #[test]
    fn classifies_bundle_entries() {
        assert!(is_dex("base/dex/classes2.dex"));
        assert!(!is_dex("base/assets/dex/a.dex"));
        assert_eq!(
            native_abi("base/lib/arm64-v8a/libfoo.so"),
            Some("arm64-v8a")
        );
        assert_eq!(native_abi("feature/lib/x86/libbar.so"), Some("x86"));
        assert_eq!(native_abi("base/assets/lib/arm64-v8a/libfoo.so"), None);
        assert!(aab::is_signature_block("META-INF/UPLOAD.RSA"));
        assert!(aab::is_signature_block("meta-inf/upload.ec"));
        assert!(!aab::is_signature_block("META-INF/MANIFEST.MF"));
    }

    fn library(abi: &str, alignment: Option<u64>) -> NativeLibrary {
        NativeLibrary {
            path: format!("base/lib/{abi}/libfoo.so"),
            abi: abi.into(),
            alignment,
        }
    }

    #[test]
    fn requires_64_bit_and_16k_aligned_libraries() {
        assert_eq!(abi_check(&[]).status, Status::Pass);
        assert_eq!(
            abi_check(&[library("armeabi-v7a", None)]).status,
            Status::Fail
        );
        let both = [
            library("armeabi-v7a", None),
            library("arm64-v8a", Some(PAGE_16K)),
        ];
        assert_eq!(abi_check(&both).status, Status::Pass);
        assert_eq!(page_size_check(&both).status, Status::Pass);

        let legacy = page_size_check(&[
            library("arm64-v8a", Some(4096)),
            library("arm64-v8a", Some(8)),
            library("x86_64", None),
        ]);
        assert_eq!(legacy.status, Status::Fail);
        assert_eq!(legacy.items.len(), 3);
        assert_eq!(legacy.items[0].detail, "LOAD 段对齐 4 KB");
        assert_eq!(legacy.items[1].detail, "LOAD 段对齐 8 B");
    }

    #[test]
    fn enforces_target_sdk() {
        let sdk = |target: &str| {
            manifest(vec![node(
                "uses-sdk",
                &[("minSdkVersion", "24"), ("targetSdkVersion", target)],
                Vec::new(),
            )])
        };
        assert_eq!(target_sdk_check(&sdk("36")).status, Status::Pass);
        assert_eq!(target_sdk_check(&sdk("35")).status, Status::Fail);
        assert_eq!(target_sdk_check(&sdk("Baklava")).status, Status::Fail);
        assert_eq!(target_sdk_check(&manifest(Vec::new())).status, Status::Fail);
    }

    #[test]
    fn rejects_debuggable_builds() {
        let app = |attributes: &[(&str, &str)]| {
            manifest(vec![node("application", attributes, Vec::new())])
        };
        assert_eq!(debuggable_check(&app(&[])).status, Status::Pass);
        assert_eq!(
            debuggable_check(&app(&[("debuggable", "false")])).status,
            Status::Pass
        );
        assert_eq!(
            debuggable_check(&app(&[("debuggable", "true")])).status,
            Status::Fail
        );
        assert_eq!(
            debuggable_check(&app(&[("testOnly", "true")])).status,
            Status::Fail
        );
    }

    #[test]
    fn flags_debug_certificates() {
        let certificate = |owner: &str| Certificate {
            owner: Some(owner.into()),
            sha256: "A".repeat(64),
        };
        assert_eq!(signer_check(Ok(None)).status, Status::Warn);
        assert_eq!(
            signer_check(Ok(Some(vec![certificate("CN=Upload, O=Example")]))).status,
            Status::Pass
        );
        assert_eq!(
            signer_check(Ok(Some(vec![certificate(
                "C=US, O=Android, CN=Android Debug"
            )])))
            .status,
            Status::Fail
        );
    }

    #[test]
    fn lists_permissions_that_need_declarations() {
        let manifest = manifest(vec![
            permission("android.permission.INTERNET"),
            permission("android.permission.READ_SMS"),
            permission("android.permission.FOREGROUND_SERVICE"),
            permission("android.permission.FOREGROUND_SERVICE_LOCATION"),
            permission("android.permission.CAMERA"),
            node(
                "application",
                &[],
                vec![node(
                    "service",
                    &[(
                        "permission",
                        "android.permission.BIND_ACCESSIBILITY_SERVICE",
                    )],
                    Vec::new(),
                )],
            ),
        ]);
        let [declaration, data_safety, all] = permission_checks(&manifest).try_into().unwrap();
        assert_eq!(declaration.status, Status::Warn);
        let declared: Vec<_> = declaration
            .items
            .iter()
            .map(|item| item.label.as_str())
            .collect();
        assert_eq!(
            declared,
            [
                "FOREGROUND_SERVICE_LOCATION",
                "READ_SMS",
                "BIND_ACCESSIBILITY_SERVICE"
            ]
        );
        assert_eq!(data_safety.items.len(), 1);
        assert_eq!(all.items.len(), 5);
    }

    fn billing_meta(version: &str) -> ManifestNode {
        manifest(vec![node(
            "application",
            &[],
            vec![node(
                "meta-data",
                &[("name", BILLING_META_DATA), ("value", version)],
                Vec::new(),
            )],
        )])
    }

    #[test]
    fn reads_billing_version_from_manifest_or_properties() {
        assert_eq!(
            billing_version(&billing_meta("8.3.0"), None),
            (Some("8.3.0".into()), true)
        );
        let properties = "version=7.1.1\nclient=billing\nbilling_client=7.1.1\n";
        assert_eq!(
            billing_version(&manifest(Vec::new()), Some(properties)),
            (Some("7.1.1".into()), false)
        );
        assert_eq!(billing_version(&manifest(Vec::new()), None), (None, false));
    }

    #[test]
    fn enforces_billing_library_major_version() {
        assert_eq!(billing_check(None, false).status, Status::Info);
        assert_eq!(
            billing_check(Some("7.1.1".into()), true).status,
            Status::Fail
        );
        assert_eq!(
            billing_check(Some("8.3.0".into()), true).status,
            Status::Pass
        );
        assert_eq!(
            billing_check(Some("9.1.0".into()), true).status,
            Status::Pass
        );
        // Found only in billing.properties: Play Console cannot see it.
        assert_eq!(
            billing_check(Some("8.3.0".into()), false).status,
            Status::Warn
        );
        assert_eq!(
            billing_check(Some("unknown".into()), true).status,
            Status::Warn
        );
    }
}
