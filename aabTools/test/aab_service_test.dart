import 'dart:io';

import 'package:archive/archive.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:aab_installer/infrastructure/aab_service.dart';

File _writeAab(String name, String manifest) {
  final archive = Archive()
    ..addFile(
        ArchiveFile.string('base/manifest/AndroidManifest.xml', manifest));
  final bytes = ZipEncoder().encode(archive);
  final file = File('${Directory.systemTemp.path}/$name')
    ..writeAsBytesSync(bytes!);
  return file;
}

void main() {
  test('rejects non-aab files', () async {
    final file = File('${Directory.systemTemp.path}/sample.apk')
      ..writeAsBytesSync([0x50, 0x4b, 0x03, 0x04]);
    addTearDown(() => file.delete());

    expect(() => AabService().inspect(file), throwsA(isA<FormatException>()));
  });

  test('reads metadata from a text manifest in an aab', () async {
    final file = _writeAab(
      'sample.aab',
      '<manifest package="com.example.app" '
          'android:versionName="1.2.3" xmlns:android="http://schemas.android.com/apk/res/android"/>',
    );
    addTearDown(() => file.delete());

    final info = await AabService().inspect(file);

    expect(info.name, 'sample.aab');
    expect(info.packageName, 'com.example.app');
    expect(info.versionName, '1.2.3');
  });

  test('reads metadata from the repository sample when available', () async {
    final file = File(
      '${Directory.current.parent.path}/HoneyLit-1.0.1-578-HoneyLit-release_fairguard_signed.aab',
    );
    if (!await file.exists()) {
      markTestSkipped('Repository sample AAB is not available');
      return;
    }

    final info = await AabService().inspect(file);

    expect(info.packageName, 'com.honeylit.bee');
    expect(info.versionName, '1.0.1');
  });

  test('writes an aab without mapping metadata', () async {
    final source = File('${Directory.systemTemp.path}/mapping-source.aab')
      ..writeAsBytesSync(
        ZipEncoder().encode(
          Archive()
            ..addFile(
              ArchiveFile.string(
                'base/manifest/AndroidManifest.xml',
                '<manifest package="com.example.app"/>',
              ),
            )
            ..addFile(ArchiveFile.string('META-INF/MANIFEST.MF', 'signature'))
            ..addFile(
              ArchiveFile.string(
                'BUNDLE-METADATA/com.android.tools.build.obfuscation/proguard.map',
                'mapping',
              ),
            )
            ..addFile(ArchiveFile.string('base/module.pb', 'module')),
        )!,
      );
    final destination = File('${Directory.systemTemp.path}/mapping-clean.aab');
    addTearDown(() async {
      if (await source.exists()) await source.delete();
      if (await destination.exists()) await destination.delete();
    });

    final removed = await AabService().writeMappingFreeCopy(
      source: source,
      destination: destination,
    );
    final output = ZipDecoder().decodeBytes(await destination.readAsBytes());

    expect(removed, 2);
    expect(output.findFile('base/manifest/AndroidManifest.xml'), isNotNull);
    expect(output.findFile('base/module.pb'), isNotNull);
    expect(output.findFile('META-INF/MANIFEST.MF'), isNull);
    expect(
      output.findFile(
        'BUNDLE-METADATA/com.android.tools.build.obfuscation/proguard.map',
      ),
      isNull,
    );
  });

  test('rejects an aab without a manifest', () async {
    final archive = Archive()
      ..addFile(ArchiveFile.string('base/module.pb', 'data'));
    final file = File('${Directory.systemTemp.path}/missing-manifest.aab')
      ..writeAsBytesSync(ZipEncoder().encode(archive)!);
    addTearDown(() => file.delete());

    expect(() => AabService().inspect(file), throwsA(isA<FormatException>()));
  });
}
