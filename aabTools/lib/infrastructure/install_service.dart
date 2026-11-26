import 'dart:async';
import 'dart:io';

import '../domain/models.dart';
import 'command_runner.dart';
import 'signing_service.dart';
import 'toolchain_service.dart';

class InstallCallbacks {
  const InstallCallbacks({this.onLog, this.onStage});

  final void Function(String message)? onLog;
  final void Function(InstallStage stage)? onStage;
}

class InstallService {
  InstallService({
    required CommandRunnerService runner,
    required ToolchainService toolchain,
    required SigningService signing,
  })  : _runner = runner,
        _toolchain = toolchain,
        _signing = signing;

  final CommandRunnerService _runner;
  final ToolchainService _toolchain;
  final SigningService _signing;

  Future<InstallResult> install({
    required AabFileInfo aab,
    required AndroidDevice device,
    required SigningConfig signingConfig,
    InstallCallbacks callbacks = const InstallCallbacks(),
  }) async {
    final tempDirectory =
        await Directory.systemTemp.createTemp('aab-installer-');
    try {
      callbacks.onStage?.call(InstallStage.validating);
      callbacks.onLog?.call('验证 AAB 文件：${aab.name}');
      if (!await aab.file.exists()) {
        throw const FormatException('AAB 文件已不存在');
      }

      callbacks.onStage?.call(InstallStage.checkingTools);
      final paths = await _toolchain.requireReady();
      callbacks.onLog?.call('adb：${paths.adb}');
      callbacks.onLog?.call('bundletool：${paths.bundletool}');

      callbacks.onStage?.call(InstallStage.preparingSignature);
      final resolvedSigning = await _signing.resolve(
        signingConfig,
        javaPath: paths.java,
      );
      callbacks.onLog?.call(
        '签名：${resolvedSigning.mode == SigningMode.debug ? '本机调试签名' : '自定义签名'}',
      );

      callbacks.onStage?.call(InstallStage.buildingApks);
      final apksFile =
          File('${tempDirectory.path}${Platform.pathSeparator}output.apks');
      final redactions = [
        resolvedSigning.password ?? '',
        resolvedSigning.effectiveKeyPassword ?? '',
        resolvedSigning.keystorePath ?? '',
      ];
      final build = await _runner.run(
        paths.java,
        [
          '-jar',
          paths.bundletool,
          'build-apks',
          '--adb=${paths.adb}',
          '--bundle=${aab.file.path}',
          '--output=${apksFile.path}',
          '--connected-device',
          '--device-id=${device.serial}',
          '--ks=${resolvedSigning.keystorePath}',
          '--ks-key-alias=${resolvedSigning.alias}',
          '--ks-pass=pass:${resolvedSigning.password ?? ''}',
          '--key-pass=pass:${resolvedSigning.effectiveKeyPassword ?? ''}',
        ],
        onOutput: callbacks.onLog,
        onError: callbacks.onLog,
        redactions: redactions,
        environment: _environmentWithAdb(paths.adb),
      );
      if (!build.succeeded) {
        throw CommandExecutionException(
            _formatCommandFailure(build, '生成 APK 失败'));
      }

      callbacks.onStage?.call(InstallStage.installing);
      final install = await _runner.run(
        paths.java,
        [
          '-jar',
          paths.bundletool,
          'install-apks',
          '--adb=${paths.adb}',
          '--apks=${apksFile.path}',
          '--device-id=${device.serial}',
        ],
        onOutput: callbacks.onLog,
        onError: callbacks.onLog,
        redactions: redactions,
      );
      if (!install.succeeded) {
        throw CommandExecutionException(
            _formatCommandFailure(install, '安装 APK 失败'));
      }

      callbacks.onStage?.call(InstallStage.completed);
      callbacks.onLog?.call('安装成功：${device.displayName}');
      return InstallResult(
        device: device,
        packageName: aab.packageName,
        versionName: aab.versionName,
        completedAt: DateTime.now(),
      );
    } finally {
      try {
        await tempDirectory.delete(recursive: true);
      } on FileSystemException {
        // The temporary directory may already have been removed by the OS.
      }
    }
  }

  void cancel() => _runner.cancel();

  Map<String, String> _environmentWithAdb(String adbPath) {
    final pathKey = Platform.environment.keys.firstWhere(
      (key) => key.toLowerCase() == 'path',
      orElse: () => 'PATH',
    );
    final currentPath = Platform.environment[pathKey] ?? '';
    final adbDirectory = File(adbPath).parent.path;
    return <String, String>{
      pathKey: [adbDirectory, currentPath]
          .where((part) => part.isNotEmpty)
          .join(Platform.isWindows ? ';' : ':'),
    };
  }

  String _formatCommandFailure(CommandResult result, String fallback) {
    final detail = result.stderr.trim().isNotEmpty
        ? result.stderr.trim()
        : result.stdout.trim();
    return detail.isEmpty ? fallback : '$fallback：$detail';
  }
}
