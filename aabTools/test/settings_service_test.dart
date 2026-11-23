import 'dart:convert';
import 'dart:io';

import 'package:aab_installer/domain/models.dart';
import 'package:aab_installer/infrastructure/settings_service.dart';
import 'package:flutter_test/flutter_test.dart';

class _TemporarySettingsService extends SettingsService {
  _TemporarySettingsService(this.dataDirectoryPath);

  @override
  final String dataDirectoryPath;
}

void main() {
  late Directory directory;
  late SettingsService service;
  late File settingsFile;

  setUp(() async {
    directory = await Directory.systemTemp.createTemp('settings-test-');
    service = _TemporarySettingsService(directory.path);
    settingsFile =
        File('${directory.path}${Platform.pathSeparator}settings.json');
  });

  tearDown(() async => directory.delete(recursive: true));

  test('ignores the old default alias when no keystore was selected', () async {
    await settingsFile.writeAsString(jsonEncode({'alias': 'aab-installer'}));

    expect((await service.load()).signingConfig.alias, isEmpty);
  });

  test('restores a saved alias even if it matches the old default', () async {
    await settingsFile.writeAsString(jsonEncode({
      'keystorePath': 'release.jks',
      'alias': 'aab-installer',
    }));

    expect((await service.load()).signingConfig.alias, 'aab-installer');
  });

  test('saves signing passwords in the application settings file', () async {
    await service.saveSigningConfig(const SigningConfig(
      mode: SigningMode.custom,
      keystorePath: 'release.jks',
      alias: 'release',
      password: 'keystore-password',
      keyPassword: 'key-password',
    ));

    final saved =
        jsonDecode(await settingsFile.readAsString()) as Map<String, dynamic>;
    expect(saved['password'], 'keystore-password');
    expect(saved['keyPassword'], 'key-password');

    final loaded = await service.load();
    expect(loaded.signingConfig.password, 'keystore-password');
    expect(loaded.signingConfig.keyPassword, 'key-password');
  });
}
