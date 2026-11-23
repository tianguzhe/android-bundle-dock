import 'dart:async';
import 'dart:io';

import 'package:flutter/foundation.dart';

import '../domain/models.dart';
import '../infrastructure/aab_service.dart';
import '../infrastructure/command_runner.dart';
import '../infrastructure/device_service.dart';
import '../infrastructure/install_service.dart';
import '../infrastructure/mapping_removal_service.dart';
import '../infrastructure/settings_service.dart';
import '../infrastructure/signing_service.dart';
import '../infrastructure/toolchain_service.dart';

class InstallerController extends ChangeNotifier {
  InstallerController({
    required AabService aabService,
    required DeviceService deviceService,
    required InstallService installService,
    required MappingRemovalService mappingRemovalService,
    required ToolchainService toolchainService,
    required SettingsService settingsService,
  })  : _aabService = aabService,
        _deviceService = deviceService,
        _installService = installService,
        _mappingRemovalService = mappingRemovalService,
        _toolchainService = toolchainService,
        _settingsService = settingsService;

  final AabService _aabService;
  final DeviceService _deviceService;
  final InstallService _installService;
  final MappingRemovalService _mappingRemovalService;
  final ToolchainService _toolchainService;
  final SettingsService _settingsService;

  InstallStage stage = InstallStage.idle;
  AabFileInfo? aab;
  List<AndroidDevice> devices = const [];
  AndroidDevice? selectedDevice;
  ToolchainStatus toolchain = const ToolchainStatus();
  SigningConfig signingConfig = const SigningConfig();
  String? logDirectory;
  ThemeModeValue themeMode = ThemeModeValue.system;
  InstallResult? result;
  String? errorMessage;
  final List<String> logs = [];
  bool isBusy = false;
  bool isInitialized = false;
  bool isScanningDevices = false;
  String? deviceScanError;
  Future<void>? _deviceRefresh;
  bool _initializing = false;
  bool _disposed = false;

  double get progress {
    switch (stage) {
      case InstallStage.idle:
        return 0;
      case InstallStage.validating:
        return 0.1;
      case InstallStage.readingBundle:
        return 0.2;
      case InstallStage.checkingTools:
        return 0.3;
      case InstallStage.findingDevices:
        return 0.4;
      case InstallStage.preparingSignature:
        return 0.5;
      case InstallStage.removingMapping:
        return 0.6;
      case InstallStage.resigning:
        return 0.65;
      case InstallStage.buildingApks:
        return 0.7;
      case InstallStage.installing:
        return 0.9;
      case InstallStage.completed:
        return 1;
      case InstallStage.failed:
      case InstallStage.cancelled:
        return 0;
    }
  }

  Future<void> initialize() async {
    if (_initializing || isBusy || isScanningDevices) return;
    _initializing = true;
    try {
      if (!isInitialized) {
        try {
          final stored = await _settingsService.load();
          signingConfig = stored.signingConfig;
          logDirectory = stored.logDirectory;
          themeMode = stored.themeMode;
        } catch (error) {
          if (!_disposed) _addLog('读取设置失败，使用默认设置：$error');
        }
      }
      if (!_disposed) await _scanDevices();
    } finally {
      _initializing = false;
      isInitialized = true;
      if (!_disposed) notifyListeners();
    }
  }

  Future<void> selectAab(File file) async {
    if (isBusy) return;
    _resetRunState();
    try {
      _setStage(InstallStage.validating);
      aab = await _aabService.inspect(file);
      _setStage(InstallStage.readingBundle);
      _addLog('已选择 ${aab!.name}，大小 ${aab!.sizeLabel}');
      if (aab!.packageName != null) {
        _addLog('应用包名：${aab!.packageName}');
      }
      if (aab!.versionName != null) {
        _addLog('版本：${aab!.versionName}');
      }
      _setStage(InstallStage.idle);
    } catch (error) {
      _fail(error);
    }
  }

  Future<void> refreshDevices() async {
    if (!isInitialized || _initializing || isBusy) return;
    await (_deviceRefresh ??= _scanDevices().whenComplete(() {
      _deviceRefresh = null;
    }));
  }

  Future<void> _scanDevices() async {
    isScanningDevices = true;
    deviceScanError = null;
    notifyListeners();
    try {
      final status = await _toolchainService.inspect();
      if (_disposed) return;
      toolchain = status;
      final adb = status.adbPath;
      if (adb == null) {
        throw const CommandExecutionException('找不到 adb，请检查工具链设置');
      }
      final detected = await _deviceService.listDevices(adb);
      if (_disposed) return;
      final previousSerial = selectedDevice?.serial;
      final ready = detected.where((device) => device.isReady);
      devices = detected;
      selectedDevice = ready
              .where((device) => device.serial == previousSerial)
              .firstOrNull ??
          ready.firstOrNull;
    } catch (error) {
      if (_disposed) return;
      devices = const [];
      selectedDevice = null;
      deviceScanError = '设备检测失败：$error';
      _addLog(deviceScanError!);
    } finally {
      isScanningDevices = false;
      if (!_disposed) notifyListeners();
    }
  }

  @override
  void dispose() {
    _disposed = true;
    super.dispose();
  }

  Future<void> install({SigningConfig? signing}) async {
    if (isBusy || isScanningDevices) return;
    if (aab == null) {
      _fail(const FormatException('请先选择 AAB 文件'));
      return;
    }
    if (selectedDevice == null || !selectedDevice!.isReady) {
      _fail(StateError('请选择一台已授权的 Android 设备'));
      return;
    }
    isBusy = true;
    result = null;
    errorMessage = null;
    logs.clear();
    notifyListeners();
    try {
      result = await _installService.install(
        aab: aab!,
        device: selectedDevice!,
        signingConfig: signing ?? signingConfig,
        callbacks: InstallCallbacks(onLog: _addLog, onStage: _setStage),
      );
    } on CommandCancelledException {
      stage = InstallStage.cancelled;
      _addLog('已取消当前操作，临时文件已清理');
    } catch (error) {
      _fail(error);
    } finally {
      isBusy = false;
      notifyListeners();
    }
  }

  Future<void> removeMappingAndInstall({SigningConfig? signing}) async {
    if (isBusy || isScanningDevices) return;
    if (aab == null) {
      _fail(const FormatException('请先选择 AAB 文件'));
      return;
    }
    if (selectedDevice == null || !selectedDevice!.isReady) {
      _fail(StateError('请选择一台已授权的 Android 设备'));
      return;
    }
    isBusy = true;
    result = null;
    errorMessage = null;
    logs.clear();
    notifyListeners();
    try {
      result = await _mappingRemovalService.removeMappingAndInstall(
        aab: aab!,
        device: selectedDevice!,
        signingConfig: signing ?? signingConfig,
        callbacks: InstallCallbacks(onLog: _addLog, onStage: _setStage),
      );
    } on CommandCancelledException {
      stage = InstallStage.cancelled;
      _addLog('已取消当前操作，临时文件已清理');
    } catch (error) {
      _fail(error);
    } finally {
      isBusy = false;
      notifyListeners();
    }
  }

  void cancel() {
    if (!isBusy) return;
    _installService.cancel();
    stage = InstallStage.cancelled;
    _addLog('已请求取消当前操作');
  }

  void setDevice(AndroidDevice? device) {
    selectedDevice = device;
    notifyListeners();
  }

  String get dataDirectoryPath => _settingsService.dataDirectoryPath;

  String get effectiveLogDirectory =>
      logDirectory ?? _settingsService.defaultLogDirectoryPath;

  void setLogDirectory(String? path) {
    logDirectory = path;
    unawaited(_settingsService.saveLogDirectory(path));
    notifyListeners();
  }

  Future<int> cleanupTemporaryFiles() async {
    var removed = 0;
    final tempRoot = Directory.systemTemp;
    await for (final entity in tempRoot.list()) {
      if (entity is! Directory ||
          !entity.path
              .split(Platform.pathSeparator)
              .last
              .startsWith('aab-installer-')) {
        continue;
      }
      try {
        await entity.delete(recursive: true);
        removed++;
      } on FileSystemException {
        // Another process may have removed the directory already.
      }
    }
    _addLog('已清理 $removed 个临时目录');
    return removed;
  }

  Future<String?> checkCustomSigning(SigningConfig config) =>
      SigningService.customConfigIssue(config);

  Future<void> saveSigningConfig(SigningConfig config) async {
    await _settingsService.saveSigningConfig(config);
    signingConfig = config;
    notifyListeners();
  }

  Future<SigningConfig?> loadSigningConfigForKeystore(String path) =>
      _settingsService.loadSigningConfigForKeystore(path);

  Future<void> setSigningMode(SigningMode mode) async {
    final config = signingConfig;
    await _settingsService.saveSigningMode(mode);
    signingConfig = SigningConfig(
      mode: mode,
      keystorePath: config.keystorePath,
      alias: config.alias,
      password: config.password,
      keyPassword: config.keyPassword,
    );
    notifyListeners();
  }

  void setThemeMode(ThemeModeValue value) {
    themeMode = value;
    unawaited(_settingsService.saveThemeMode(value));
    notifyListeners();
  }

  Future<void> exportLogs(File file) async {
    await file.writeAsString(logs.join('\n'));
  }

  String get logsText => logs.join('\n');

  void clearLogs() {
    logs.clear();
    notifyListeners();
  }

  void _resetRunState() {
    errorMessage = null;
    result = null;
    logs.clear();
  }

  void _setStage(InstallStage value) {
    stage = value;
    notifyListeners();
  }

  void _addLog(String message) {
    final timestamp = DateTime.now().toLocal().toString().substring(11, 19);
    logs.add('[$timestamp] $message');
    notifyListeners();
  }

  void _fail(Object error) {
    stage = InstallStage.failed;
    errorMessage = error
        .toString()
        .replaceFirst('FormatException: ', '')
        .replaceFirst('Bad state: ', '');
    _addLog(errorMessage!);
    notifyListeners();
  }
}

extension FirstOrNull<T> on Iterable<T> {
  T? get firstOrNull => isEmpty ? null : first;
}

InstallerController createInstallerController() {
  final runner = CommandRunnerService();
  final toolchain = ToolchainService();
  final settings = SettingsService();
  return InstallerController(
    aabService: AabService(),
    deviceService: DeviceService(runner),
    installService: InstallService(
      runner: runner,
      toolchain: toolchain,
      signing: SigningService(runner),
    ),
    mappingRemovalService: MappingRemovalService(
      runner: runner,
      toolchain: toolchain,
      signing: SigningService(runner),
      aabService: AabService(),
    ),
    toolchainService: toolchain,
    settingsService: settings,
  );
}
