import 'dart:async';
import 'dart:io';

import '../domain/models.dart';
import 'aab_service.dart';
import 'command_runner.dart';
import 'install_service.dart';
import 'signing_service.dart';
import 'toolchain_service.dart';

class MappingRemovalService {
  MappingRemovalService({
    required CommandRunnerService runner,
    required ToolchainService toolchain,
    required SigningService signing,
    required AabService aabService,
  })  : _runner = runner,
        _toolchain = toolchain,
        _signing = signing,
        _aabService = aabService;

  final CommandRunnerService _runner;
  final ToolchainService _toolchain;
  final SigningService _signing;
  final AabService _aabService;

  Future<InstallResult> removeMappingAndInstall({
    required AabFileInfo aab,
    required AndroidDevice device,
    required SigningConfig signingConfig,
    InstallCallbacks callbacks = const InstallCallbacks(),
  }) async {
    final tempDirectory =
        await Directory.systemTemp.createTemp('aab-installer-mapping-');
    try {
      callbacks.onStage?.call(InstallStage.validating);
      callbacks.onLog?.call('验证 AAB 文件：${aab.name}');
      if (!await aab.file.exists()) {
        throw const FormatException('AAB 文件已不存在');
      }

      callbacks.onStage?.call(InstallStage.checkingTools);
      final paths = await _toolchain.requireReady(requireJarsigner: true);
      callbacks.onLog?.call('adb：${paths.adb}');
      callbacks.onLog?.call('bundletool：${paths.bundletool}');
      callbacks.onLog?.call('jarsigner：${paths.jarsigner}');

      callbacks.onStage?.call(InstallStage.preparingSignature);
      final resolvedSigning = await _signing.resolve(
        signingConfig,
        javaPath: paths.java,
      );
      callbacks.onLog?.call(
        '签名：${resolvedSigning.mode == SigningMode.debug ? '本机调试签名' : '自定义签名'}',
      );

      callbacks.onStage?.call(InstallStage.removingMapping);
      final sanitizedInput = File(
        '${tempDirectory.path}${Platform.pathSeparator}${aab.name}',
      );
      final removed = await _aabService.writeMappingFreeCopy(
        source: aab.file,
        destination: sanitizedInput,
      );
      callbacks.onLog?.call('已删除 $removed 个混淆映射相关 ZIP 条目');

      callbacks.onStage?.call(InstallStage.resigning);
      final signedTemp = File(_signedBundlePath(sanitizedInput.path));
      final redactions = [
        resolvedSigning.password ?? '',
        resolvedSigning.effectiveKeyPassword ?? '',
        resolvedSigning.keystorePath ?? '',
      ];
      final sign = await _runner.run(
        paths.jarsigner!,
        [
          '-keystore',
          resolvedSigning.keystorePath!,
          '-storepass',
          resolvedSigning.password ?? '',
          '-keypass',
          resolvedSigning.effectiveKeyPassword ?? '',
          '-signedjar',
          signedTemp.path,
          sanitizedInput.path,
          resolvedSigning.alias,
        ],
        onOutput: callbacks.onLog,
        onError: callbacks.onLog,
        redactions: redactions,
      );
      if (!sign.succeeded) {
        throw CommandExecutionException(
          _formatCommandFailure(sign, '重新签名 AAB 失败'),
        );
      }
      if (!await signedTemp.exists()) {
        throw const CommandExecutionException('jarsigner 未生成签名后的 AAB 文件');
      }

      final outputAab = File(_signedBundlePath(aab.file.path));
      if (await outputAab.exists()) await outputAab.delete();
      await signedTemp.copy(outputAab.path);
      callbacks.onLog?.call('签名后的 AAB：${outputAab.path}');

      callbacks.onStage?.call(InstallStage.buildingApks);
      final outputApks = File(_replaceExtension(outputAab.path, '.apks'));
      if (await outputApks.exists()) await outputApks.delete();
      final build = await _runner.run(
        paths.java,
        [
          '-jar',
          paths.bundletool,
          'build-apks',
          '--bundle=${outputAab.path}',
          '--output=${outputApks.path}',
          '--ks=${resolvedSigning.keystorePath}',
          '--ks-pass=pass:${resolvedSigning.password ?? ''}',
          '--ks-key-alias=${resolvedSigning.alias}',
          '--key-pass=pass:${resolvedSigning.effectiveKeyPassword ?? ''}',
        ],
        onOutput: callbacks.onLog,
        onError: callbacks.onLog,
        redactions: redactions,
        environment: _environmentWithAdb(paths.adb),
      );
      if (!build.succeeded) {
        throw CommandExecutionException(
          _formatCommandFailure(build, '生成 APK 失败'),
        );
      }
      callbacks.onLog?.call('APK Set：${outputApks.path}');

      callbacks.onStage?.call(InstallStage.installing);
      final install = await _runner.run(
        paths.java,
        [
          '-jar',
          paths.bundletool,
          'install-apks',
          '--adb=${paths.adb}',
          '--apks=${outputApks.path}',
          '--device-id=${device.serial}',
        ],
        onOutput: callbacks.onLog,
        onError: callbacks.onLog,
        redactions: redactions,
        environment: _environmentWithAdb(paths.adb),
      );
      if (!install.succeeded) {
        throw CommandExecutionException(
          _formatCommandFailure(install, '安装 APK 失败'),
        );
      }

      callbacks.onStage?.call(InstallStage.completed);
      callbacks.onLog?.call('删除混淆映射后安装成功：${device.displayName}');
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

  String _signedBundlePath(String path) {
    return '${_replaceExtension(path, '')}_jarsigner_signed.aab';
  }

  String _replaceExtension(String path, String extension) {
    final lowerPath = path.toLowerCase();
    if (lowerPath.endsWith('.aab')) {
      return '${path.substring(0, path.length - 4)}$extension';
    }
    return '$path$extension';
  }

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
