import 'dart:ffi';
import 'dart:io';

import '../domain/models.dart';

class ToolchainPaths {
  const ToolchainPaths({
    required this.java,
    required this.adb,
    required this.bundletool,
    this.jarsigner,
  });

  final String java;
  final String adb;
  final String bundletool;
  final String? jarsigner;
}

class ToolchainService {
  ToolchainStatus _lastStatus = const ToolchainStatus();

  ToolchainStatus get lastStatus => _lastStatus;

  Future<ToolchainStatus> inspect() async {
    final roots = _runtimeRoots();
    final platform = Platform.isWindows ? 'windows' : 'macos';
    final architecture = Abi.current() == Abi.macosArm64 ? 'arm64' : 'x64';
    final platformRoots = roots.map(
      (root) =>
          '$root${Platform.pathSeparator}$platform${Platform.pathSeparator}$architecture',
    );
    final adbFileName = 'adb${Platform.isWindows ? '.exe' : ''}';
    final javaFileName = 'java${Platform.isWindows ? '.exe' : ''}';
    final jarsignerFileName = 'jarsigner${Platform.isWindows ? '.exe' : ''}';
    final adbCandidates = <String>[
      for (final root in platformRoots)
        '$root${Platform.pathSeparator}adb${Platform.pathSeparator}$adbFileName',
      for (final root in platformRoots)
        '$root${Platform.pathSeparator}$adbFileName',
      if (Platform.isMacOS)
        '/Users/${Platform.environment['USER'] ?? ''}/Library/Android/sdk/platform-tools/adb',
      if (Platform.isWindows) 'adb.exe' else 'adb',
    ];
    final javaCandidates = <String>[
      for (final root in platformRoots)
        '$root${Platform.pathSeparator}java${Platform.pathSeparator}bin${Platform.pathSeparator}$javaFileName',
      for (final root in platformRoots)
        '$root${Platform.pathSeparator}$javaFileName',
      if (Platform.isWindows) 'java.exe' else 'java',
    ];
    final bundletoolCandidates = [
      for (final root in roots) '$root${Platform.pathSeparator}bundletool.jar',
    ];

    final adb = await _firstExecutable(adbCandidates);
    final java = await _firstExecutable(javaCandidates);
    final jarsignerCandidates = <String>[
      if (java != null)
        '${File(java).parent.path}${Platform.pathSeparator}$jarsignerFileName',
      for (final root in platformRoots)
        '$root${Platform.pathSeparator}java${Platform.pathSeparator}bin${Platform.pathSeparator}$jarsignerFileName',
      for (final root in platformRoots)
        '$root${Platform.pathSeparator}$jarsignerFileName',
      if (Platform.isWindows) 'jarsigner.exe' else 'jarsigner',
    ];
    final jarsigner = await _firstExecutable(jarsignerCandidates);
    final bundletool = _firstExisting(bundletoolCandidates);
    final isReady = adb != null && java != null && bundletool != null;
    _lastStatus = ToolchainStatus(
      javaPath: java,
      adbPath: adb,
      bundletoolPath: bundletool,
      jarsignerPath: jarsigner,
      isReady: isReady,
      message: isReady ? '工具链已就绪' : '缺少 Java、adb 或 bundletool',
    );
    return _lastStatus;
  }

  Future<ToolchainPaths> requireReady({bool requireJarsigner = false}) async {
    final status = await inspect();
    if (!status.isReady) {
      throw StateError('工具链未就绪，请在设置中检查 Java、adb 和 bundletool');
    }
    if (requireJarsigner && status.jarsignerPath == null) {
      throw StateError(
        '找不到 jarsigner，请确认使用的是完整 JDK，或将 jarsigner 加入 PATH',
      );
    }
    return ToolchainPaths(
      java: status.javaPath!,
      adb: status.adbPath!,
      bundletool: status.bundletoolPath!,
      jarsigner: status.jarsignerPath,
    );
  }

  List<String> _runtimeRoots() {
    final executableDirectory = File(Platform.resolvedExecutable).parent.path;
    return [
      if (Platform.isMacOS) '$executableDirectory/../Resources/runtime',
      if (Platform.isMacOS)
        '$executableDirectory/../Frameworks/App.framework/Resources/flutter_assets/resources/runtime',
      if (Platform.isWindows)
        '$executableDirectory\\data\\flutter_assets\\resources\\runtime',
      '${Directory.current.path}${Platform.pathSeparator}resources${Platform.pathSeparator}runtime',
    ];
  }

  Future<String?> _firstExecutable(List<String> candidates) async {
    for (final candidate in candidates) {
      if (candidate.contains(Platform.pathSeparator)) {
        if (await File(candidate).exists()) return candidate;
      } else {
        try {
          final result = await Process.run(
            Platform.isWindows ? 'where' : 'which',
            [candidate],
            runInShell: Platform.isWindows,
          );
          if (result.exitCode == 0) {
            final value =
                result.stdout.toString().split(RegExp(r'\r?\n')).first.trim();
            if (value.isNotEmpty) return value;
          }
        } catch (_) {
          // Continue checking the remaining candidates.
        }
      }
    }
    return null;
  }

  String? _firstExisting(List<String> candidates) {
    for (final candidate in candidates) {
      if (File(candidate).existsSync()) return candidate;
    }
    return null;
  }
}
