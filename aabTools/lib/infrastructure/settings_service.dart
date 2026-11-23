import 'dart:async';
import 'dart:convert';
import 'dart:io';

import '../domain/models.dart';

class StoredSettings {
  const StoredSettings({
    this.themeMode = ThemeModeValue.system,
    this.signingConfig = const SigningConfig(),
    this.logDirectory,
  });

  final ThemeModeValue themeMode;
  final SigningConfig signingConfig;
  final String? logDirectory;
}

enum ThemeModeValue { system, light, dark }

class SettingsService {
  SettingsService();

  Future<void> _pendingWrite = Future.value();

  Future<StoredSettings> load() async {
    await _pendingWrite;
    final file = await _settingsFile();
    Map<String, dynamic> values = const {};
    if (await file.exists()) {
      try {
        final decoded = jsonDecode(await file.readAsString());
        if (decoded is Map<String, dynamic>) values = decoded;
      } on FormatException {
        values = const {};
      }
    }

    final password = _asString(values['password']);
    final keyPassword = _asString(values['keyPassword']) ?? password;

    final keystorePath = _asString(values['keystorePath']);
    final savedAlias = _asString(values['alias']) ?? '';
    // Older versions saved a default alias before a keystore was selected.
    final alias =
        (keystorePath?.trim().isEmpty ?? true) && savedAlias == 'aab-installer'
            ? ''
            : savedAlias;

    return StoredSettings(
      themeMode: _parseTheme(_asString(values['themeMode'])),
      logDirectory:
          _asString(values['logDirectory']) ?? defaultLogDirectoryPath,
      signingConfig: SigningConfig(
        mode: values['signingMode'] == 'debug'
            ? SigningMode.debug
            : SigningMode.custom,
        keystorePath: keystorePath,
        alias: alias,
        password: password,
        keyPassword: keyPassword,
      ),
    );
  }

  Future<void> saveThemeMode(ThemeModeValue value) => _update((current) {
        current['themeMode'] = value.name;
      });

  Future<void> saveLogDirectory(String? path) => _update((current) {
        if (path == null || path.trim().isEmpty) {
          current.remove('logDirectory');
        } else {
          current['logDirectory'] = path;
        }
      });

  Future<void> saveSigningMode(SigningMode mode) => _update((current) {
        current['signingMode'] = mode.name;
      });

  Future<void> saveSigningConfig(SigningConfig config) => _update((current) {
        final password = config.password;
        final keyPassword = config.effectiveKeyPassword;
        current
          ..['signingMode'] = config.mode.name
          ..['keystorePath'] = config.keystorePath
          ..['alias'] = config.alias;
        if (password == null || password.isEmpty) {
          current.remove('password');
        } else {
          current['password'] = password;
        }
        if (keyPassword == null || keyPassword.isEmpty) {
          current.remove('keyPassword');
        } else {
          current['keyPassword'] = keyPassword;
        }
      });

  Future<void> _update(FutureOr<void> Function(Map<String, dynamic>) change) {
    final write = _pendingWrite.then((_) async {
      final values = await _readFileValues();
      await change(values);
      await _writeFileValues(values);
    });
    _pendingWrite = write.catchError((Object _) {});
    return write;
  }

  String get dataDirectoryPath {
    final base = Platform.isWindows
        ? (Platform.environment['APPDATA'] ?? Directory.systemTemp.path)
        : (Platform.environment['HOME'] ?? Directory.systemTemp.path);
    return '$base${Platform.pathSeparator}${Platform.isWindows ? 'AAB Installer' : 'Library/Application Support/AAB Installer'}';
  }

  String get defaultLogDirectoryPath =>
      '$dataDirectoryPath${Platform.pathSeparator}logs';

  Future<File> _settingsFile() async {
    final directory = Directory(dataDirectoryPath);
    await directory.create(recursive: true);
    return File('${directory.path}${Platform.pathSeparator}settings.json');
  }

  Future<Map<String, dynamic>> _readFileValues() async {
    final file = await _settingsFile();
    if (!await file.exists()) return <String, dynamic>{};
    try {
      final decoded = jsonDecode(await file.readAsString());
      return decoded is Map<String, dynamic>
          ? Map<String, dynamic>.from(decoded)
          : <String, dynamic>{};
    } catch (_) {
      return <String, dynamic>{};
    }
  }

  Future<void> _writeFileValues(Map<String, dynamic> values) async {
    final file = await _settingsFile();
    await file
        .writeAsString(const JsonEncoder.withIndent('  ').convert(values));
  }

  String? _asString(Object? value) => value is String ? value : null;

  ThemeModeValue _parseTheme(String? value) {
    return switch (value) {
      'light' => ThemeModeValue.light,
      'dark' => ThemeModeValue.dark,
      _ => ThemeModeValue.system,
    };
  }
}
