import 'dart:io';

import '../domain/models.dart';
import 'command_runner.dart';

class SigningService {
  const SigningService(this._runner);

  final CommandRunnerService _runner;

  Future<String> ensureDebugKeystore({required String javaPath}) async {
    final home = Platform.isWindows
        ? (Platform.environment['APPDATA'] ?? Directory.systemTemp.path)
        : (Platform.environment['HOME'] ?? Directory.systemTemp.path);
    final directory = Directory('$home${Platform.pathSeparator}.aab-installer');
    await directory.create(recursive: true);
    final keystore = File(
      '${directory.path}${Platform.pathSeparator}debug.keystore',
    );
    if (await keystore.exists()) return keystore.path;

    final keytool = await _findKeytool(javaPath);
    if (keytool == null) {
      throw const CommandExecutionException(
        '找不到 keytool，请确认 Java 运行时包含 keytool，或将 keytool 加入 PATH',
      );
    }
    final result = await _runner.run(keytool, [
      '-genkeypair',
      '-v',
      '-keystore',
      keystore.path,
      '-alias',
      'aab-installer',
      '-keyalg',
      'RSA',
      '-keysize',
      '2048',
      '-validity',
      '10000',
      '-storepass',
      'android',
      '-keypass',
      'android',
      '-dname',
      'CN=AAB Installer, OU=Tools, O=AAB Installer, L=Local, ST=Local, C=US',
      '-noprompt',
    ], redactions: const [
      'android'
    ]);
    if (!result.succeeded || !await keystore.exists()) {
      throw CommandExecutionException(
        result.stderr.isEmpty ? '无法生成调试签名' : result.stderr,
      );
    }
    return keystore.path;
  }

  Future<String?> _findKeytool(String javaPath) async {
    final javaDirectory = File(javaPath).parent.path;
    final bundled =
        '$javaDirectory${Platform.pathSeparator}${Platform.isWindows ? 'keytool.exe' : 'keytool'}';
    if (await File(bundled).exists()) return bundled;

    try {
      final result = await Process.run(
        Platform.isWindows ? 'where' : 'which',
        [Platform.isWindows ? 'keytool.exe' : 'keytool'],
        runInShell: Platform.isWindows,
      );
      if (result.exitCode == 0) {
        final path =
            result.stdout.toString().split(RegExp(r'\r?\n')).first.trim();
        if (path.isNotEmpty && await File(path).exists()) return path;
      }
    } on ProcessException {
      // The caller receives a structured missing-tool error below.
    }
    return null;
  }

  static Future<String?> customConfigIssue(SigningConfig config) async {
    final path = config.keystorePath;
    if (path == null || path.trim().isEmpty) return '请选择 Keystore 文件。';
    if (config.alias.trim().isEmpty) return '请输入 Keystore 别名。';
    if (config.password == null || config.password!.isEmpty) {
      return '请输入 Keystore 密码。';
    }
    if (config.effectiveKeyPassword == null ||
        config.effectiveKeyPassword!.isEmpty) {
      return '请输入别名私钥密码。';
    }
    if (!await File(path).exists()) return '找不到所选 Keystore，请重新选择。';
    return null;
  }

  Future<SigningConfig> resolve(
    SigningConfig config, {
    required String javaPath,
  }) async {
    if (config.mode == SigningMode.custom) {
      final issue = await customConfigIssue(config);
      if (issue != null) throw FormatException(issue);
      return config;
    }
    final keystorePath = await ensureDebugKeystore(javaPath: javaPath);
    return SigningConfig(
      mode: SigningMode.debug,
      keystorePath: keystorePath,
      alias: 'aab-installer',
      password: 'android',
      keyPassword: 'android',
    );
  }
}
