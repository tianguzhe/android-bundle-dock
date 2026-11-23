import 'dart:io';

const applicationVersion = '0.1.0';

enum InstallStage {
  idle,
  validating,
  readingBundle,
  checkingTools,
  findingDevices,
  preparingSignature,
  removingMapping,
  resigning,
  buildingApks,
  installing,
  completed,
  failed,
  cancelled,
}

extension InstallStageLabel on InstallStage {
  String get label {
    switch (this) {
      case InstallStage.idle:
        return '等待安装';
      case InstallStage.validating:
        return '验证文件';
      case InstallStage.readingBundle:
        return '读取 AAB';
      case InstallStage.checkingTools:
        return '检查工具链';
      case InstallStage.findingDevices:
        return '查找设备';
      case InstallStage.preparingSignature:
        return '准备签名';
      case InstallStage.removingMapping:
        return '删除混淆映射';
      case InstallStage.resigning:
        return '重新签名';
      case InstallStage.buildingApks:
        return '生成 APK';
      case InstallStage.installing:
        return '安装应用';
      case InstallStage.completed:
        return '安装完成';
      case InstallStage.failed:
        return '安装失败';
      case InstallStage.cancelled:
        return '已取消';
    }
  }
}

class AabFileInfo {
  const AabFileInfo({
    required this.file,
    required this.sizeBytes,
    this.packageName,
    this.versionName,
  });

  final File file;
  final int sizeBytes;
  final String? packageName;
  final String? versionName;

  String get name =>
      file.uri.pathSegments.isEmpty ? file.path : file.uri.pathSegments.last;

  String get sizeLabel {
    if (sizeBytes < 1024 * 1024) {
      return '${(sizeBytes / 1024).toStringAsFixed(1)} KB';
    }
    return '${(sizeBytes / (1024 * 1024)).toStringAsFixed(1)} MB';
  }
}

class AndroidDevice {
  const AndroidDevice({
    required this.serial,
    required this.state,
    this.model,
    this.product,
  });

  final String serial;
  final String state;
  final String? model;
  final String? product;

  bool get isReady => state == 'device';

  String get displayName => model?.isNotEmpty == true ? model! : serial;

  String get subtitle =>
      [if (product?.isNotEmpty == true) product!, serial].join(' · ');
}

enum SigningMode { debug, custom }

class SigningConfig {
  const SigningConfig({
    this.mode = SigningMode.custom,
    this.keystorePath,
    this.alias = '',
    this.password,
    this.keyPassword,
  });

  final SigningMode mode;
  final String? keystorePath;
  final String alias;
  final String? password;
  final String? keyPassword;

  String? get effectiveKeyPassword => keyPassword ?? password;
}

class ToolchainStatus {
  const ToolchainStatus({
    this.javaPath,
    this.adbPath,
    this.bundletoolPath,
    this.jarsignerPath,
    this.isReady = false,
    this.message = '尚未检查工具链',
  });

  final String? javaPath;
  final String? adbPath;
  final String? bundletoolPath;
  final String? jarsignerPath;
  final bool isReady;
  final String message;
}

class InstallResult {
  const InstallResult({
    required this.device,
    required this.packageName,
    required this.versionName,
    required this.completedAt,
  });

  final AndroidDevice device;
  final String? packageName;
  final String? versionName;
  final DateTime completedAt;
}
