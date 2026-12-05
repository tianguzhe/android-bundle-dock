use std::{
    fs::File,
    io::{BufReader, Read},
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, bail, ensure};
use prost::Message;
use quick_xml::{Reader, events::Event};
use zip::{ZipArchive, ZipWriter};

use crate::process::Cancellation;

const MANIFEST: &str = "base/manifest/AndroidManifest.xml";
const MAX_MANIFEST_SIZE: u64 = 32 * 1024 * 1024;
const MAPPING: &str = "BUNDLE-METADATA/com.android.tools.build.obfuscation";

pub struct Bundle {
    pub path: PathBuf,
    pub size: u64,
    pub package: Option<String>,
    pub version: Option<String>,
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
    ensure!(
        path.extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("aab")),
        "请选择 .aab 文件"
    );
    let file = File::open(&path).context("无法打开 AAB 文件")?;
    let size = file.metadata()?.len();
    ensure!(size > 0, "AAB 文件为空");
    let mut archive =
        ZipArchive::new(BufReader::new(file)).context("文件不是有效的 ZIP/AAB 文件")?;
    let manifest = archive
        .by_name(MANIFEST)
        .context("AAB 缺少 base/manifest/AndroidManifest.xml")?;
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
    let metadata = read_manifest(&bytes).context("无法解析 AndroidManifest.xml")?;
    Ok(Bundle {
        path,
        size,
        package: metadata.package,
        version: metadata.version,
    })
}

pub fn remove_mapping(source: &Path, destination: &Path, cancel: &Cancellation) -> Result<usize> {
    let mut source = ZipArchive::new(BufReader::new(File::open(source)?))?;
    let mut output = ZipWriter::new(File::create_new(destination)?);
    output.set_raw_comment(source.comment().into());
    let mut removed = 0;
    for index in 0..source.len() {
        cancel.check()?;
        let entry = source.by_index_raw(index)?;
        let name = entry.name().replace('\\', "/");
        if [MAPPING, "META-INF"].iter().any(|root| {
            name == *root
                || name
                    .strip_prefix(root)
                    .is_some_and(|rest| rest.starts_with('/'))
        }) {
            removed += 1;
        } else {
            output.raw_copy_file(entry)?;
        }
    }
    output.finish()?;
    Ok(removed)
}

#[derive(Default)]
struct Metadata {
    package: Option<String>,
    version: Option<String>,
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
struct CompiledItem {
    #[prost(message, optional, tag = "2")]
    string: Option<CompiledString>,
    #[prost(message, optional, tag = "3")]
    raw_string: Option<CompiledString>,
}

#[derive(Message)]
struct CompiledString {
    #[prost(string, tag = "1")]
    value: String,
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
    let manifest = XmlNode::decode(bytes)?
        .element
        .context("缺少 manifest 节点")?;
    ensure!(manifest.name == "manifest", "缺少 manifest 节点");
    let mut metadata = Metadata::default();
    for attribute in manifest.attributes {
        let value = if attribute.value.is_empty() {
            attribute
                .compiled_item
                .and_then(|item| item.string.or(item.raw_string))
                .map(|s| s.value)
        } else {
            Some(attribute.value)
        };
        match attribute.name.as_str() {
            "package" => metadata.package = value,
            "versionName" => metadata.version = value,
            _ => {}
        }
    }
    Ok(metadata)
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
                    _ => continue,
                };
                let mut value = binary_string(strings, u32_at(attr, 8)?);
                if value.is_none() && attr[15] == 3 {
                    value = binary_string(strings, u32_at(attr, 16)?);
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
}
