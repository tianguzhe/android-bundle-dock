import 'dart:convert';
import 'dart:io';

import 'package:archive/archive.dart';

import '../domain/models.dart';

class AabService {
  Future<AabFileInfo> inspect(File file) async {
    if (!await file.exists()) {
      throw const FormatException('找不到 AAB 文件');
    }
    if (!file.path.toLowerCase().endsWith('.aab')) {
      throw const FormatException('请选择 .aab 文件');
    }
    final size = await file.length();
    if (size == 0) {
      throw const FormatException('AAB 文件为空');
    }
    final bytes = await file.readAsBytes();
    if (bytes.length < 4 || bytes[0] != 0x50 || bytes[1] != 0x4b) {
      throw const FormatException('文件不是有效的 ZIP/AAB 文件');
    }

    try {
      final archive = ZipDecoder().decodeBytes(bytes);
      final manifest = archive.findFile('base/manifest/AndroidManifest.xml');
      if (manifest == null) {
        throw const FormatException('AAB 缺少 base/manifest/AndroidManifest.xml');
      }
      final metadata = _readManifest(manifest.content as List<int>);
      return AabFileInfo(
        file: file,
        sizeBytes: size,
        packageName: metadata.packageName,
        versionName: metadata.versionName,
      );
    } on FormatException {
      rethrow;
    } catch (error) {
      throw FormatException('无法读取 AAB 内容：$error');
    }
  }

  Future<int> writeMappingFreeCopy({
    required File source,
    required File destination,
  }) async {
    if (!await source.exists()) {
      throw const FormatException('AAB 文件已不存在');
    }

    final archive = ZipDecoder().decodeBytes(await source.readAsBytes());
    final filtered = Archive()..comment = archive.comment;
    var removed = 0;
    for (final file in archive) {
      if (_isMappingEntry(file.name)) {
        removed++;
        continue;
      }

      final content = file.content;
      final copy = ArchiveFile(
        file.name,
        file.size,
        content is List<int> ? List<int>.from(content) : content,
      )
        ..mode = file.mode
        ..ownerId = file.ownerId
        ..groupId = file.groupId
        ..lastModTime = file.lastModTime
        ..isFile = file.isFile
        ..isSymbolicLink = file.isSymbolicLink
        ..nameOfLinkedFile = file.nameOfLinkedFile
        ..comment = file.comment
        ..compress = file.compress;
      filtered.addFile(copy);
    }

    final bytes = ZipEncoder().encode(filtered);
    if (bytes == null) throw const FormatException('无法生成处理后的 AAB 文件');
    await destination.parent.create(recursive: true);
    await destination.writeAsBytes(bytes, flush: true);
    return removed;
  }

  bool _isMappingEntry(String name) {
    final normalized = name.replaceAll('\\', '/');
    return normalized == 'META-INF' ||
        normalized.startsWith('META-INF/') ||
        normalized == 'BUNDLE-METADATA/com.android.tools.build.obfuscation' ||
        normalized.startsWith(
          'BUNDLE-METADATA/com.android.tools.build.obfuscation/',
        );
  }

  _ManifestMetadata _readManifest(List<int> bytes) {
    if (bytes.isEmpty) throw const FormatException('AndroidManifest.xml 为空');
    final text = utf8.decode(bytes, allowMalformed: true);
    if (text.trimLeft().startsWith('<')) {
      return _readTextManifest(text);
    }
    final binaryMetadata = _readBinaryManifest(bytes);
    if (binaryMetadata.packageName != null ||
        binaryMetadata.versionName != null) {
      return binaryMetadata;
    }
    return _readBundleProtoManifest(bytes);
  }

  _ManifestMetadata _readTextManifest(String xml) {
    final packageName = RegExp(r'''\bpackage\s*=\s*[\"\']([^\"\']+)[\"\']''')
        .firstMatch(xml)
        ?.group(1);
    final versionName = RegExp(
      r'''(?:android:)?versionName\s*=\s*[\"\']([^\"\']+)[\"\']''',
    ).firstMatch(xml)?.group(1);
    return _ManifestMetadata(packageName, versionName);
  }

  _ManifestMetadata _readBundleProtoManifest(List<int> bytes) {
    final packagePattern = RegExp(
      r'(?<![A-Za-z0-9_.])([A-Za-z_][A-Za-z0-9_]*(?:\.[A-Za-z_][A-Za-z0-9_]*)+)(?![A-Za-z0-9_.])',
    );
    final versionPattern =
        RegExp(r'(?<![A-Za-z0-9])\d+(?:\.\d+){1,3}(?![A-Za-z0-9])');
    String? packageName;
    String? versionName;
    final text = String.fromCharCodes(
      bytes.map((byte) => byte >= 0x20 && byte <= 0x7e ? byte : 0x20),
    );
    for (final match in packagePattern.allMatches(text)) {
      final candidate = match.group(1)!;
      if (candidate.contains('schemas.android.com') ||
          candidate.startsWith('android.')) {
        continue;
      }
      packageName = candidate;
      break;
    }
    versionName = versionPattern.firstMatch(text)?.group(0);
    return _ManifestMetadata(packageName, versionName);
  }

  _ManifestMetadata _readBinaryManifest(List<int> bytes) {
    final reader = _BinaryXmlReader(bytes);
    final strings = <String>[];
    String? packageName;
    String? versionName;
    while (reader.offset + 8 <= bytes.length) {
      final chunkStart = reader.offset;
      final type = reader.u16();
      final headerSize = reader.u16();
      final chunkSize = reader.u32();
      if (chunkSize < headerSize || chunkStart + chunkSize > bytes.length) {
        break;
      }

      if (type == 0x0001) {
        strings
          ..clear()
          ..addAll(reader.readStringPool(chunkStart, headerSize, chunkSize));
      } else if (type == 0x0102 && strings.isNotEmpty) {
        if (headerSize < 16) {
          reader.offset = chunkStart + chunkSize;
          continue;
        }
        reader.offset = chunkStart + headerSize;
        reader.skip(8); // namespace and element name
        final attributeStart = reader.u16();
        final attributeSize = reader.u16();
        final attributeCount = reader.u16();
        reader.skip(6); // id, class and style indexes
        if (attributeSize < 20) {
          reader.offset = chunkStart + chunkSize;
          continue;
        }
        final attributesStart = chunkStart + headerSize + attributeStart;
        final attributesEnd = attributesStart + attributeCount * attributeSize;
        if (attributesStart < chunkStart ||
            attributesEnd > chunkStart + chunkSize) {
          reader.offset = chunkStart + chunkSize;
          continue;
        }
        reader.offset = attributesStart;
        for (var index = 0; index < attributeCount; index++) {
          final attributeEnd = reader.offset + attributeSize;
          if (attributeEnd > attributesEnd) break;
          reader.u32(); // namespace
          final nameIndex = reader.u32();
          final rawValueIndex = reader.u32();
          reader.u16(); // value size
          reader.u8(); // value type padding
          final valueType = reader.u8();
          final valueData = reader.u32();
          final name = reader.stringAt(strings, nameIndex);
          final raw = reader.stringAt(strings, rawValueIndex);
          final value = raw ??
              (valueType == 0x03 ? reader.stringAt(strings, valueData) : null);
          if (name == 'package') packageName ??= value;
          if (name == 'versionName') versionName ??= value;
          reader.offset = attributeEnd;
        }
        if (packageName != null && versionName != null) break;
      }
      reader.offset = chunkStart + chunkSize;
    }
    return _ManifestMetadata(packageName, versionName);
  }
}

class _ManifestMetadata {
  const _ManifestMetadata(this.packageName, this.versionName);
  final String? packageName;
  final String? versionName;
}

class _BinaryXmlReader {
  _BinaryXmlReader(this.bytes);
  final List<int> bytes;
  int offset = 0;

  int u8() => bytes[offset++];
  int u16() => u8() | (u8() << 8);
  int u32() => u16() | (u16() << 16);
  void skip(int count) => offset += count;

  List<String> readStringPool(int start, int headerSize, int chunkSize) {
    offset = start + 8;
    final stringCount = u32();
    u32(); // styleCount
    final flags = u32();
    final stringsOffset = u32();
    skip(4);
    final offsets = List<int>.generate(stringCount, (_) => u32());
    final dataStart = start + stringsOffset;
    return offsets.map((relative) {
      final position = dataStart + relative;
      return flags & 0x100 == 0 ? _readUtf8(position) : _readUtf16(position);
    }).toList();
  }

  String _readUtf8(int position) {
    var index = position;
    final first = _readLength8(index);
    index = first.next;
    final second = _readLength8(index);
    index = second.next;
    return utf8.decode(bytes.sublist(index, index + second.value),
        allowMalformed: true);
  }

  String _readUtf16(int position) {
    var index = position;
    final length = bytes[index] | (bytes[index + 1] << 8);
    index += 2;
    final units = <int>[];
    for (var i = 0; i < length; i++) {
      units.add(bytes[index] | (bytes[index + 1] << 8));
      index += 2;
    }
    return String.fromCharCodes(units);
  }

  ({int value, int next}) _readLength8(int position) {
    final first = bytes[position];
    if (first & 0x80 == 0) return (value: first, next: position + 1);
    return (
      value: ((first & 0x7f) << 8) | bytes[position + 1],
      next: position + 2,
    );
  }

  String? stringAt(List<String> strings, int index) {
    return index < strings.length ? strings[index] : null;
  }
}
