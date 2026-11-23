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

  test('stores and restores multiple signing profiles by keystore fingerprint',
      () async {
    final firstFile = File.fromUri(directory.uri.resolve('first.jks'))
      ..writeAsStringSync('first keystore');
    final secondFile = File.fromUri(directory.uri.resolve('second.jks'))
      ..writeAsStringSync('second keystore');
    await service.saveSigningConfig(SigningConfig(
      keystorePath: firstFile.path,
      alias: 'first-alias',
      password: 'first-password',
      keyPassword: 'first-key-password',
    ));
    await service.saveSigningConfig(SigningConfig(
      keystorePath: secondFile.path,
      alias: 'second-alias',
      password: 'second-password',
      keyPassword: 'second-key-password',
    ));

    final first = await service.loadSigningConfigForKeystore(firstFile.path);
    final second = await service.loadSigningConfigForKeystore(secondFile.path);
    final missing = await service.loadSigningConfigForKeystore(
        File.fromUri(directory.uri.resolve('missing.jks')).path);

    expect(first?.alias, 'first-alias');
    expect(first?.password, 'first-password');
    expect(first?.effectiveKeyPassword, 'first-key-password');
    expect(second?.alias, 'second-alias');
    expect(second?.password, 'second-password');
    expect(second?.effectiveKeyPassword, 'second-key-password');
    expect(missing, isNull);
  });
}
