import 'dart:io';

import 'package:aab_installer/domain/models.dart';
import 'package:aab_installer/infrastructure/aab_service.dart';
import 'package:aab_installer/infrastructure/command_runner.dart';
import 'package:aab_installer/infrastructure/install_service.dart';
import 'package:aab_installer/infrastructure/mapping_removal_service.dart';
import 'package:aab_installer/infrastructure/signing_service.dart';
import 'package:aab_installer/infrastructure/toolchain_service.dart';
import 'package:flutter_test/flutter_test.dart';

class _Tools extends ToolchainService {
  static const adb = '/SDK path/platform-tools/adb';

  @override
  Future<ToolchainPaths> requireReady({bool requireJarsigner = false}) async =>
      const ToolchainPaths(
        java: '/jdk/bin/java',
        adb: adb,
        bundletool: '/tools/bundletool.jar',
        jarsigner: '/jdk/bin/jarsigner',
      );
}

class _Runner extends CommandRunnerService {
  final commands = <List<String>>[];

  @override
  Future<CommandResult> run(
    String executable,
    List<String> arguments, {
    CommandLineCallback? onOutput,
    CommandLineCallback? onError,
    Iterable<String> redactions = const [],
    Duration? timeout,
    Map<String, String>? environment,
  }) async {
    commands.add(List.of(arguments));
    if (arguments.contains('install-apks') ||
        (arguments.contains('build-apks') &&
            arguments.contains('--connected-device'))) {
      // Model a desktop launch where Java cannot discover adb through PATH.
      if (!arguments.contains('--adb=${_Tools.adb}')) {
        return const CommandResult(
          exitCode: 1,
          stdout: '',
          stderr: 'Unable to determine the location of ADB',
        );
      }
    }
    if (arguments.contains('-signedjar')) {
      await File(arguments[arguments.indexOf('-signedjar') + 1])
          .writeAsString('signed bundle');
    }
    return const CommandResult(exitCode: 0, stdout: '', stderr: '');
  }
}

class _AabService extends AabService {
  @override
  Future<int> writeMappingFreeCopy({
    required File source,
    required File destination,
  }) async {
    await source.copy(destination.path);
    return 0;
  }
}

void main() {
  for (final removeMapping in [false, true]) {
    test('passes detected adb to bundletool (removeMapping: $removeMapping)',
        () async {
      final directory = await Directory.systemTemp.createTemp('install-test-');
      addTearDown(() => directory.delete(recursive: true));
      final bundle = File.fromUri(directory.uri.resolve('input.aab'));
      await bundle.writeAsString('bundle');
      final keystore = File.fromUri(directory.uri.resolve('release.jks'));
      await keystore.writeAsString('keystore');
      final runner = _Runner();
      final tools = _Tools();
      final signing = SigningService(runner);
      final config = SigningConfig(
        keystorePath: keystore.path,
        alias: 'release',
        password: 'test-password',
      );
      final aab = AabFileInfo(file: bundle, sizeBytes: 6);
      const device = AndroidDevice(serial: 'test-device', state: 'device');
      final stages = <InstallStage>[];
      final callbacks = InstallCallbacks(onStage: stages.add);

      if (removeMapping) {
        await MappingRemovalService(
          runner: runner,
          toolchain: tools,
          signing: signing,
          aabService: _AabService(),
        ).removeMappingAndInstall(
          aab: aab,
          device: device,
          signingConfig: config,
          callbacks: callbacks,
        );
      } else {
        await InstallService(
          runner: runner,
          toolchain: tools,
          signing: signing,
        ).install(
          aab: aab,
          device: device,
          signingConfig: config,
          callbacks: callbacks,
        );
      }

      expect(stages.last, InstallStage.completed);
      final install = runner.commands
          .singleWhere((arguments) => arguments.contains('install-apks'));
      expect(install, contains('--adb=${_Tools.adb}'));
      expect(install, contains('--device-id=test-device'));
    });
  }
}
