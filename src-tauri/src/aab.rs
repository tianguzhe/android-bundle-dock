use std::{
    borrow::Cow,
    fs::File,
    io::{BufReader, BufWriter, Read, Write},
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, bail, ensure};
use prost::{
    Message,
    encoding::{DecodeContext, WireType, decode_key, decode_varint, skip_field},
};
use quick_xml::{Reader, events::Event};
use serde::Serialize;
use zip::{ZipArchive, ZipWriter};

use crate::process::Cancellation;

const MANIFEST: &str = "base/manifest/AndroidManifest.xml";
const APK_MANIFEST: &str = "AndroidManifest.xml";
const RESOURCES: &str = "base/resources.pb";
/// Resource tables of large apps run to tens of MB; anything bigger is not a real table.
const MAX_RESOURCES_SIZE: u64 = 256 * 1024 * 1024;
const MAX_RESOURCES_PREALLOC: u64 = 16 * 1024 * 1024;
const MAX_MANIFEST_SIZE: u64 = 32 * 1024 * 1024;
const MAPPING: &str = "BUNDLE-METADATA/com.android.tools.build.obfuscation";

pub fn is_signature_block(name: &str) -> bool {
    if !name
        .get(..9)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("META-INF/"))
    {
        return false;
    }
    [".RSA", ".DSA", ".EC"].iter().any(|ext| {
        name.len() >= ext.len()
            && name.is_char_boundary(name.len() - ext.len())
            && name[name.len() - ext.len()..].eq_ignore_ascii_case(ext)
    })
}

/// Fast central-directory check for whether a bundle contains a JAR signature block.
pub fn has_signature_block(path: &Path) -> bool {
    let Ok(file) = File::open(path) else {
        return false;
    };
    let Ok(archive) = ZipArchive::new(BufReader::new(file)) else {
        return false;
    };
    (0..archive.len())
        .filter_map(|index| archive.name_for_index(index))
        .any(is_signature_block)
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PackageKind {
    Aab,
    Apk,
}

pub struct Bundle {
    pub kind: PackageKind,
    pub path: PathBuf,
    pub size: u64,
    pub package: Option<String>,
    pub version: Option<String>,
    pub version_code: Option<String>,
    /// `android:label` of the application, resolved from the resource table.
    pub app_name: Option<String>,
}

impl Bundle {
    pub fn name(&self) -> String {
        self.path
            .file_name()
            .unwrap_or(self.path.as_os_str())
            .to_string_lossy()
            .into_owned()
    }

    pub fn size_label(&self) -> String {
        if self.size < 1024 * 1024 {
            format!("{:.1} KB", self.size as f64 / 1024.0)
        } else {
            format!("{:.1} MB", self.size as f64 / (1024.0 * 1024.0))
        }
    }
}

pub fn inspect(path: PathBuf) -> Result<Bundle> {
    let kind = match path.extension() {
        Some(ext) if ext.eq_ignore_ascii_case("aab") => PackageKind::Aab,
        Some(ext) if ext.eq_ignore_ascii_case("apk") => PackageKind::Apk,
        _ => bail!("请选择 .aab 或 .apk 文件"),
    };
    let metadata = path.metadata().context("无法访问应用包")?;
    ensure!(metadata.is_file(), "请选择应用包文件");
    let size = metadata.len();
    ensure!(size > 0, "应用包文件为空");
    let file = File::open(&path).context("无法打开应用包")?;
    let mut archive =
        ZipArchive::new(BufReader::new(file)).context("文件不是有效的 Android 应用包")?;
    let bytes = match kind {
        PackageKind::Aab => read_manifest_bytes(&mut archive)?,
        PackageKind::Apk => read_manifest_entry(&mut archive, APK_MANIFEST)?,
    };
    let metadata = read_manifest(&bytes).context("无法解析 AndroidManifest.xml")?;
    // The app name is a display nicety: a missing or unreadable resource
    // table must not block installing, so failures fall back to no name.
    let app_name = metadata.label.or_else(|| {
        if kind == PackageKind::Apk {
            return None;
        }
        let id = metadata.label_resource?;
        let resources = read_resource_bytes(&mut archive).ok()?;
        resolve_resource_string(&resources, id)
    });
    Ok(Bundle {
        kind,
        path,
        size,
        package: metadata.package,
        version: metadata.version,
        version_code: metadata.version_code,
        app_name,
    })
}

pub fn remove_mapping(source: &Path, destination: &Path, cancel: &Cancellation) -> Result<usize> {
    let mut source = ZipArchive::new(BufReader::new(File::open(source)?))?;
    let mut output = ZipWriter::new(BufWriter::new(File::create_new(destination)?));
    output.set_raw_comment(source.comment().into());
    let mut removed = 0;
    for index in 0..source.len() {
        cancel.check()?;
        let entry = source.by_index_raw(index)?;
        let raw_name = entry.name();
        let name: Cow<'_, str> = if raw_name.contains('\\') {
            Cow::Owned(raw_name.replace('\\', "/"))
        } else {
            Cow::Borrowed(raw_name)
        };
        if is_stripped_entry(&name) {
            removed += 1;
        } else {
            output.raw_copy_file(entry)?;
        }
    }
    output.finish()?.flush()?;
    Ok(removed)
}

fn is_stripped_entry(name: &str) -> bool {
    let is_root = |root: &str, case_insensitive: bool| {
        if case_insensitive {
            name.eq_ignore_ascii_case(root)
                || name
                    .get(..root.len())
                    .is_some_and(|prefix| prefix.eq_ignore_ascii_case(root))
                    && name[root.len()..].starts_with('/')
        } else {
            name == root
                || name
                    .strip_prefix(root)
                    .is_some_and(|rest| rest.starts_with('/'))
        }
    };
    is_root(MAPPING, false) || is_root("META-INF", true)
}

#[derive(Default)]
struct Metadata {
    package: Option<String>,
    version: Option<String>,
    version_code: Option<String>,
    label: Option<String>,
    /// Resource id when `android:label` points at a string resource.
    label_resource: Option<u32>,
}

// aapt2 Resources.proto. Only fields used by the manifest reader are declared.
#[derive(Message)]
struct XmlNode {
    #[prost(message, optional, tag = "1")]
    element: Option<XmlElement>,
}

#[derive(Message)]
struct XmlElement {
    #[prost(string, tag = "3")]
    name: String,
    #[prost(message, repeated, tag = "4")]
    attributes: Vec<XmlAttribute>,
    #[prost(message, repeated, tag = "5")]
    children: Vec<XmlNode>,
}

#[derive(Message)]
struct XmlAttribute {
    #[prost(string, tag = "2")]
    name: String,
    #[prost(string, tag = "3")]
    value: String,
    #[prost(message, optional, tag = "6")]
    compiled_item: Option<CompiledItem>,
}

#[derive(Message)]
struct Reference {
    #[prost(uint32, tag = "2")]
    id: u32,
}

#[derive(Message)]
struct CompiledItem {
    #[prost(message, optional, tag = "1")]
    reference: Option<Reference>,
    #[prost(message, optional, tag = "2")]
    string: Option<CompiledString>,
    #[prost(message, optional, tag = "3")]
    raw_string: Option<CompiledString>,
    #[prost(message, optional, tag = "7")]
    primitive: Option<Primitive>,
}

/// `Primitive` is a oneof in Resources.proto; optional fields decode the
/// same wire format and only the variants the audit reads are declared.
#[derive(Message)]
struct Primitive {
    #[prost(int32, optional, tag = "6")]
    int_decimal: Option<i32>,
    #[prost(uint32, optional, tag = "7")]
    int_hexadecimal: Option<u32>,
    #[prost(bool, optional, tag = "8")]
    boolean: Option<bool>,
}

impl XmlAttribute {
    /// Source text when aapt2 kept it, otherwise the compiled value.
    fn text(&self) -> Option<String> {
        if !self.value.is_empty() {
            return Some(self.value.clone());
        }
        let item = self.compiled_item.as_ref()?;
        if let Some(string) = item.string.as_ref().or(item.raw_string.as_ref()) {
            return Some(string.value.clone());
        }
        let primitive = item.primitive.as_ref()?;
        primitive
            .int_decimal
            .map(|value| value.to_string())
            .or_else(|| primitive.int_hexadecimal.map(|value| value.to_string()))
            .or_else(|| primitive.boolean.map(|value| value.to_string()))
    }
}

/// Owned view of a manifest element for the pre-submission audit.
#[derive(Debug, Default)]
pub struct ManifestNode {
    pub name: String,
    attributes: Vec<(String, String)>,
    /// Attributes compiled to resource references, e.g. `@string/app_name`.
    references: Vec<(String, u32)>,
    pub children: Vec<ManifestNode>,
}

impl ManifestNode {
    #[cfg(test)]
    pub fn new(name: &str, attributes: &[(&str, &str)], children: Vec<ManifestNode>) -> Self {
        Self {
            name: name.into(),
            attributes: attributes
                .iter()
                .map(|(key, value)| ((*key).into(), (*value).into()))
                .collect(),
            references: Vec::new(),
            children,
        }
    }

    /// Looks up an attribute by local name (namespace prefixes are not stored).
    pub fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    pub fn reference(&self, name: &str) -> Option<u32> {
        self.references
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, id)| *id)
    }

    pub fn children_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a ManifestNode> {
        self.children.iter().filter(move |child| child.name == name)
    }
}

impl From<XmlElement> for ManifestNode {
    fn from(element: XmlElement) -> Self {
        Self {
            attributes: element
                .attributes
                .iter()
                .filter_map(|attribute| Some((attribute.name.clone(), attribute.text()?)))
                .collect(),
            references: element
                .attributes
                .iter()
                .filter_map(|attribute| {
                    let id = attribute.compiled_item.as_ref()?.reference.as_ref()?.id;
                    (id != 0).then(|| (attribute.name.clone(), id))
                })
                .collect(),
            name: element.name,
            children: element
                .children
                .into_iter()
                .filter_map(|node| node.element.map(Self::from))
                .collect(),
        }
    }
}

/// Parses the full manifest tree. Bundles always store the aapt2 protobuf
/// form, so the text and binary fallbacks of `read_manifest` are not needed.
pub fn read_manifest_tree(bytes: &[u8]) -> Result<ManifestNode> {
    let manifest = XmlNode::decode(bytes)?
        .element
        .context("缺少 manifest 节点")?;
    ensure!(manifest.name == "manifest", "缺少 manifest 节点");
    Ok(manifest.into())
}

/// Reads `base/manifest/AndroidManifest.xml` with the same size guard as [`inspect`].
pub fn read_manifest_bytes<R: Read + std::io::Seek>(
    archive: &mut ZipArchive<R>,
) -> Result<Vec<u8>> {
    read_manifest_entry(archive, MANIFEST)
}

fn read_manifest_entry<R: Read + std::io::Seek>(
    archive: &mut ZipArchive<R>,
    name: &str,
) -> Result<Vec<u8>> {
    let manifest = archive
        .by_name(name)
        .with_context(|| format!("应用包缺少 {name}"))?;
    let mut bytes = Vec::new();
    manifest
        .take(MAX_MANIFEST_SIZE + 1)
        .read_to_end(&mut bytes)
        .context("无法读取 AndroidManifest.xml")?;
    ensure!(!bytes.is_empty(), "AndroidManifest.xml 为空");
    ensure!(
        bytes.len() as u64 <= MAX_MANIFEST_SIZE,
        "AndroidManifest.xml 过大"
    );
    Ok(bytes)
}

#[derive(Message)]
struct CompiledString {
    #[prost(string, tag = "1")]
    value: String,
}

// aapt2 Resources.proto `ResourceTable`, reduced to what resolving a
// string resource needs. Only the single matching entry is decoded at runtime;
// the outer table wrappers are used in tests to encode fixtures.
#[cfg(test)]
#[derive(Message)]
struct ResourceTable {
    #[prost(message, repeated, tag = "2")]
    packages: Vec<ResourcePackage>,
}

#[cfg(test)]
#[derive(Message)]
struct ResourcePackage {
    #[prost(message, optional, tag = "1")]
    id: Option<NumericId>,
    #[prost(message, repeated, tag = "3")]
    types: Vec<ResourceType>,
}

#[cfg(test)]
#[derive(Message)]
struct ResourceType {
    #[prost(message, optional, tag = "1")]
    id: Option<NumericId>,
    #[prost(message, repeated, tag = "3")]
    entries: Vec<ResourceEntry>,
}

#[derive(Message)]
struct ResourceEntry {
    #[prost(message, optional, tag = "1")]
    id: Option<NumericId>,
    #[prost(message, repeated, tag = "6")]
    values: Vec<ConfigValue>,
}

/// PackageId, TypeId and EntryId share this shape.
#[derive(Message)]
struct NumericId {
    #[prost(uint32, tag = "1")]
    id: u32,
}

#[derive(Message)]
struct ConfigValue {
    #[prost(message, optional, tag = "1")]
    config: Option<Configuration>,
    #[prost(message, optional, tag = "2")]
    value: Option<ResourceValue>,
}

#[derive(Message)]
struct Configuration {
    #[prost(string, tag = "3")]
    locale: String,
}

#[derive(Message)]
struct ResourceValue {
    #[prost(message, optional, tag = "4")]
    item: Option<CompiledItem>,
}

impl ResourceEntry {
    fn default_item(&self) -> Option<&CompiledItem> {
        let locale_less = |value: &&ConfigValue| {
            value
                .config
                .as_ref()
                .is_none_or(|config| config.locale.is_empty())
        };
        let value = self
            .values
            .iter()
            .find(locale_less)
            .or(self.values.first())?;
        value.value.as_ref()?.item.as_ref()
    }
}

/// Resolves a string resource directly from serialized `resources.pb` bytes,
/// skipping all non-matching packages, types, and entries without decoding them.
/// Prefers the default (locale-less) configuration and follows up to 4 aliases.
fn resolve_resource_string(bytes: &[u8], mut id: u32) -> Option<String> {
    for _ in 0..4 {
        let entry = find_resource_entry(bytes, id)?;
        let item = entry.default_item()?;
        if let Some(text) = item.string.as_ref().or(item.raw_string.as_ref()) {
            return Some(text.value.clone());
        }
        id = item.reference.as_ref()?.id;
    }
    None
}

fn find_resource_entry(table: &[u8], id: u32) -> Option<ResourceEntry> {
    let package_id = id >> 24;
    let type_id = (id >> 16) & 0xff;
    let entry_id = id & 0xffff;
    let package = find_embedded_with_id(table, 2, package_id)?;
    let kind = find_embedded_with_id(package, 3, type_id)?;
    let entry = find_embedded_with_id(kind, 3, entry_id)?;
    ResourceEntry::decode(entry).ok()
}

/// Scans a protobuf message for a repeated length-delimited sub-message at
/// `target_tag` whose nested `NumericId` (tag 1) matches `target_id`.
fn find_embedded_with_id(mut bytes: &[u8], target_tag: u32, target_id: u32) -> Option<&[u8]> {
    while !bytes.is_empty() {
        let (tag, wire_type) = decode_key(&mut bytes).ok()?;
        if tag == target_tag && wire_type == WireType::LengthDelimited {
            let len = usize::try_from(decode_varint(&mut bytes).ok()?).ok()?;
            let (message, rest) = bytes.split_at_checked(len)?;
            bytes = rest;
            if numeric_id_of(message).unwrap_or(0) == target_id {
                return Some(message);
            }
        } else {
            skip_field(wire_type, tag, &mut bytes, DecodeContext::default()).ok()?;
        }
    }
    None
}

/// Reads the optional `NumericId` field (tag 1) of a ResourcePackage,
/// ResourceType, or ResourceEntry without decoding sibling fields.
fn numeric_id_of(mut bytes: &[u8]) -> Option<u32> {
    while !bytes.is_empty() {
        let (tag, wire_type) = decode_key(&mut bytes).ok()?;
        if tag == 1 && wire_type == WireType::LengthDelimited {
            let len = usize::try_from(decode_varint(&mut bytes).ok()?).ok()?;
            let (message, _) = bytes.split_at_checked(len)?;
            return NumericId::decode(message).ok().map(|numeric| numeric.id);
        }
        skip_field(wire_type, tag, &mut bytes, DecodeContext::default()).ok()?;
    }
    None
}

fn read_resource_bytes<R: Read + std::io::Seek>(archive: &mut ZipArchive<R>) -> Result<Vec<u8>> {
    let entry = archive.by_name(RESOURCES)?;
    let prealloc = entry.size().min(MAX_RESOURCES_PREALLOC) as usize;
    let mut bytes = Vec::with_capacity(prealloc);
    entry.take(MAX_RESOURCES_SIZE + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 <= MAX_RESOURCES_SIZE, "resources.pb 过大");
    Ok(bytes)
}

fn read_manifest(bytes: &[u8]) -> Result<Metadata> {
    let text = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    if text
        .iter()
        .copied()
        .find(|byte| !byte.is_ascii_whitespace())
        == Some(b'<')
    {
        return read_text_manifest(text);
    }
    if bytes.starts_with(&[3, 0, 8, 0]) {
        return binary_manifest(bytes).context("无效的二进制 XML");
    }
    let manifest = read_manifest_tree(bytes)?;
    let application = manifest.children_named("application").next();
    let owned = |value: Option<&str>| value.map(str::to_owned);
    Ok(Metadata {
        package: owned(manifest.attribute("package")),
        version: owned(manifest.attribute("versionName")),
        version_code: owned(manifest.attribute("versionCode")),
        label_resource: application.and_then(|app| app.reference("label")),
        // A literal label; "@string/..." source text is resolved via the id.
        label: owned(application.and_then(|app| app.attribute("label")))
            .filter(|label| !label.starts_with('@')),
    })
}

fn read_text_manifest(bytes: &[u8]) -> Result<Metadata> {
    let mut xml = Reader::from_reader(bytes);
    loop {
        match xml.read_event()? {
            Event::Start(element) | Event::Empty(element) => {
                ensure!(
                    element.local_name().as_ref() == b"manifest",
                    "缺少 manifest 节点"
                );
                let mut metadata = Metadata::default();
                for attribute in element.attributes() {
                    let attribute = attribute?;
                    let target = match attribute.key.local_name().as_ref() {
                        b"package" => &mut metadata.package,
                        b"versionName" => &mut metadata.version,
                        b"versionCode" => &mut metadata.version_code,
                        _ => continue,
                    };
                    *target = Some(
                        attribute
                            .decode_and_unescape_value(xml.decoder())?
                            .into_owned(),
                    );
                }
                return Ok(metadata);
            }
            Event::Eof => bail!("缺少 manifest 节点"),
            _ => {}
        }
    }
}

fn binary_manifest(bytes: &[u8]) -> Option<Metadata> {
    let mut chunks = bytes.get(8..u32_at(bytes, 4)? as usize)?;
    let mut strings = &[][..];
    while !chunks.is_empty() {
        let kind = u16_at(chunks, 0)?;
        let header = u16_at(chunks, 2)? as usize;
        let size = u32_at(chunks, 4)? as usize;
        if !(8..=size).contains(&header) {
            return None;
        }
        let chunk = chunks.get(..size)?;
        if kind == 1 {
            strings = chunk;
        } else if kind == 0x0102
            && binary_string(strings, u32_at(chunk, header + 4)?)?.as_str() == "manifest"
        {
            let start = header + u16_at(chunk, header + 8)? as usize;
            let stride = u16_at(chunk, header + 10)? as usize;
            let count = u16_at(chunk, header + 12)? as usize;
            if stride < 20 {
                return None;
            }
            let mut metadata = Metadata::default();
            for attr in chunk
                .get(start..start + stride * count)?
                .chunks_exact(stride)
            {
                let target = match binary_string(strings, u32_at(attr, 4)?)?.as_str() {
                    "package" => &mut metadata.package,
                    "versionName" => &mut metadata.version,
                    "versionCode" => &mut metadata.version_code,
                    _ => continue,
                };
                let mut value = binary_string(strings, u32_at(attr, 8)?);
                if value.is_none() {
                    let data = u32_at(attr, 16)?;
                    value = match attr[15] {
                        3 => binary_string(strings, data),
                        0x10 | 0x11 => Some(data.to_string()),
                        _ => None,
                    };
                }
                *target = value;
            }
            return Some(metadata);
        }
        chunks = chunks.get(size..)?;
    }
    None
}

fn binary_string(pool: &[u8], index: u32) -> Option<String> {
    if index >= u32_at(pool, 8)? {
        return None;
    }
    let table = u16_at(pool, 2)? as usize;
    let base = u32_at(pool, 20)? as usize;
    let offset = u32_at(pool, table.checked_add((index as usize).checked_mul(4)?)?)? as usize;
    let data = pool.get(base.checked_add(offset)?..)?;
    if u32_at(pool, 16)? & 0x100 != 0 {
        let (_, data) = length8(data)?;
        let (length, data) = length8(data)?;
        return Some(String::from_utf8_lossy(data.get(..length)?).into_owned());
    }
    let first = u16_at(data, 0)? as usize;
    let (length, start) = if first & 0x8000 == 0 {
        (first, 2usize)
    } else {
        (((first & 0x7fff) << 16) | u16_at(data, 2)? as usize, 4)
    };
    let end = start.checked_add(length.checked_mul(2)?)?;
    let units: Vec<_> = data
        .get(start..end)?
        .as_chunks::<2>()
        .0
        .iter()
        .copied()
        .map(u16::from_le_bytes)
        .collect();
    Some(String::from_utf16_lossy(&units))
}

fn length8(data: &[u8]) -> Option<(usize, &[u8])> {
    let first = *data.first()? as usize;
    if first & 0x80 == 0 {
        Some((first, &data[1..]))
    } else {
        Some((((first & 0x7f) << 8) | *data.get(1)? as usize, &data[2..]))
    }
}

fn u16_at(bytes: &[u8], offset: usize) -> Option<u16> {
    Some(u16::from_le_bytes(
        bytes.get(offset..)?.get(..2)?.try_into().ok()?,
    ))
}

fn u32_at(bytes: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        bytes.get(offset..)?.get(..4)?.try_into().ok()?,
    ))
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    #[test]
    fn reads_aapt2_manifest_and_preserves_the_original_zip() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let input = directory.path().join("input.aab");
        let output = directory.path().join("output.aab");
        let mut writer = ZipWriter::new(File::create(&input)?);
        let manifest = XmlNode {
            element: Some(XmlElement {
                name: "manifest".into(),
                attributes: vec![
                    XmlAttribute {
                        name: "package".into(),
                        value: "com.example.app".into(),
                        compiled_item: None,
                    },
                    XmlAttribute {
                        name: "versionName".into(),
                        value: "release-1".into(),
                        compiled_item: None,
                    },
                ],
                children: Vec::new(),
            }),
        };
        writer.start_file(MANIFEST, zip::write::SimpleFileOptions::default())?;
        writer.write_all(&manifest.encode_to_vec())?;
        for entry in [
            "META-INF/SIGN.RSA",
            "BUNDLE-METADATA/com.android.tools.build.obfuscation/mapping.txt",
            "base/keep",
        ] {
            writer.start_file(entry, zip::write::SimpleFileOptions::default())?;
            writer.write_all(b"data")?;
        }
        writer.finish()?;
        let original = std::fs::read(&input)?;
        assert_eq!(
            remove_mapping(&input, &output, &Cancellation::default())?,
            2
        );
        assert_eq!(std::fs::read(input)?, original);
        let bundle = inspect(output.clone())?;
        assert_eq!(bundle.package.as_deref(), Some("com.example.app"));
        assert_eq!(bundle.version.as_deref(), Some("release-1"));
        let archive = ZipArchive::new(File::open(output)?)?;
        assert_eq!(archive.file_names().count(), 2);
        assert!(archive.file_names().any(|name| name == "base/keep"));
        Ok(())
    }

    fn string_value(value: &str) -> CompiledItem {
        CompiledItem {
            string: Some(CompiledString {
                value: value.into(),
            }),
            ..Default::default()
        }
    }

    fn config(locale: &str, value: &str) -> ConfigValue {
        ConfigValue {
            config: Some(Configuration {
                locale: locale.into(),
            }),
            value: Some(ResourceValue {
                item: Some(string_value(value)),
            }),
        }
    }

    /// Mirrors `bundletool dump resources`: 0x7f130097 string/app_name.
    fn table(values: Vec<ConfigValue>) -> ResourceTable {
        let id = |id| Some(NumericId { id });
        ResourceTable {
            packages: vec![ResourcePackage {
                id: id(0x7f),
                types: vec![ResourceType {
                    id: id(0x13),
                    entries: vec![ResourceEntry {
                        id: id(0x97),
                        values,
                    }],
                }],
            }],
        }
    }

    #[test]
    fn resolves_string_resources_preferring_the_default_locale() {
        let localized = table(vec![config("zh-CN", "音频"), config("", "AudioBliss")]).encode_to_vec();
        assert_eq!(
            resolve_resource_string(&localized, 0x7f130097).as_deref(),
            Some("AudioBliss")
        );
        assert_eq!(resolve_resource_string(&localized, 0x7f130098), None);
        let localized_only = table(vec![config("fr", "Audio")]).encode_to_vec();
        assert_eq!(
            resolve_resource_string(&localized_only, 0x7f130097).as_deref(),
            Some("Audio")
        );
    }

    #[test]
    fn follows_string_resource_aliases_and_skips_unrelated_types() {
        let id = |id| Some(NumericId { id });
        let bytes = ResourceTable {
            packages: vec![ResourcePackage {
                id: id(0x7f),
                types: vec![
                    ResourceType {
                        id: id(0x01),
                        entries: vec![ResourceEntry {
                            id: id(0x01),
                            values: vec![config("", "ignored")],
                        }],
                    },
                    ResourceType {
                        id: id(0x13),
                        entries: vec![
                            ResourceEntry {
                                id: id(0x10),
                                values: vec![ConfigValue {
                                    config: None,
                                    value: Some(ResourceValue {
                                        item: Some(CompiledItem {
                                            reference: Some(Reference { id: 0x7f130097 }),
                                            ..Default::default()
                                        }),
                                    }),
                                }],
                            },
                            ResourceEntry {
                                id: id(0x97),
                                values: vec![config("", "ResolvedAlias")],
                            },
                        ],
                    },
                ],
            }],
        }
        .encode_to_vec();

        assert_eq!(
            resolve_resource_string(&bytes, 0x7f130010).as_deref(),
            Some("ResolvedAlias")
        );
    }

    #[test]
    fn reads_app_name_and_version_code() -> Result<()> {
        let attribute = |name: &str, value: &str| XmlAttribute {
            name: name.into(),
            value: value.into(),
            compiled_item: None,
        };
        let manifest = XmlNode {
            element: Some(XmlElement {
                name: "manifest".into(),
                attributes: vec![
                    attribute("package", "com.kstudio.khitkun"),
                    attribute("versionName", "2.4.2"),
                    attribute("versionCode", "1374"),
                ],
                children: vec![XmlNode {
                    element: Some(XmlElement {
                        name: "application".into(),
                        attributes: vec![XmlAttribute {
                            name: "label".into(),
                            value: "@string/app_name".into(),
                            compiled_item: Some(CompiledItem {
                                reference: Some(Reference { id: 0x7f130097 }),
                                ..Default::default()
                            }),
                        }],
                        children: Vec::new(),
                    }),
                }],
            }),
        };
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("app.aab");
        let mut writer = ZipWriter::new(File::create(&path)?);
        writer.start_file(MANIFEST, zip::write::SimpleFileOptions::default())?;
        writer.write_all(&manifest.encode_to_vec())?;
        writer.start_file(RESOURCES, zip::write::SimpleFileOptions::default())?;
        writer.write_all(&table(vec![config("", "AudioBliss")]).encode_to_vec())?;
        writer.finish()?;

        let bundle = inspect(path)?;
        assert_eq!(bundle.app_name.as_deref(), Some("AudioBliss"));
        assert_eq!(bundle.version.as_deref(), Some("2.4.2"));
        assert_eq!(bundle.version_code.as_deref(), Some("1374"));
        Ok(())
    }
}
