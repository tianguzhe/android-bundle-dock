import 'dart:async';
import 'dart:io';

import 'package:aab_installer/application/installer_controller.dart';
import 'package:aab_installer/domain/models.dart';
import 'package:aab_installer/infrastructure/aab_service.dart';
import 'package:aab_installer/infrastructure/command_runner.dart';
import 'package:aab_installer/infrastructure/device_service.dart';
import 'package:aab_installer/infrastructure/install_service.dart';
import 'package:aab_installer/infrastructure/mapping_removal_service.dart';
import 'package:aab_installer/infrastructure/settings_service.dart';
import 'package:aab_installer/infrastructure/signing_service.dart';
import 'package:aab_installer/infrastructure/toolchain_service.dart';
import 'package:aab_installer/presentation/app.dart';
import 'package:desktop_drop/desktop_drop.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

class _Settings extends SettingsService {
  _Settings(this.signingConfig);

  final SigningConfig signingConfig;

  @override
  Future<StoredSettings> load() async =>
      StoredSettings(signingConfig: signingConfig);

  @override
  Future<void> saveSigningMode(SigningMode mode) async {}
}

class _Tools extends ToolchainService {
  @override
  Future<ToolchainStatus> inspect() async =>
      const ToolchainStatus(adbPath: 'test-adb', isReady: true);
}

class _Devices extends DeviceService {
  const _Devices(super.runner, this.detect);

  final Future<List<AndroidDevice>> Function() detect;

  @override
  Future<List<AndroidDevice>> listDevices(String adbPath) {
    expect(adbPath, 'test-adb');
    return detect();
  }
}

class _MappingRemovalRecorder extends MappingRemovalService {
  _MappingRemovalRecorder(CommandRunnerService runner, ToolchainService tools)
      : super(
            runner: runner,
            toolchain: tools,
            signing: SigningService(runner),
            aabService: AabService());

  final signingsUsed = <SigningConfig>[];

  @override
  Future<InstallResult> removeMappingAndInstall({
    required AabFileInfo aab,
    required AndroidDevice device,
    required SigningConfig signingConfig,
    InstallCallbacks callbacks = const InstallCallbacks(),
  }) async {
    signingsUsed.add(signingConfig);
    return InstallResult(
      device: device,
      packageName: aab.packageName,
      versionName: aab.versionName,
      completedAt: DateTime.now(),
    );
  }
}

class _InstallRecorder extends InstallService {
  _InstallRecorder(CommandRunnerService runner, ToolchainService tools)
      : super(
            runner: runner, toolchain: tools, signing: SigningService(runner));

  final signingsUsed = <SigningConfig>[];

  @override
  Future<InstallResult> install({
    required AabFileInfo aab,
    required AndroidDevice device,
    required SigningConfig signingConfig,
    InstallCallbacks callbacks = const InstallCallbacks(),
  }) async {
    signingsUsed.add(signingConfig);
    return InstallResult(
      device: device,
      packageName: aab.packageName,
      versionName: aab.versionName,
      completedAt: DateTime.now(),
    );
  }
}

Future<_InstallRecorder> _openHome(
  WidgetTester tester, {
  SigningConfig signingConfig = const SigningConfig(),
  Future<List<AndroidDevice>> Function()? detectDevices,
  bool settle = true,
}) async {
  final runner = CommandRunnerService();
  final tools = _Tools();
  final installer = _InstallRecorder(runner, tools);
  final mappingRemoval = _MappingRemovalRecorder(runner, tools);
  const device = AndroidDevice(serial: 'test-device', state: 'device');
  final controller = InstallerController(
    aabService: AabService(),
    deviceService: _Devices(runner, detectDevices ?? () async => [device]),
    installService: installer,
    mappingRemovalService: mappingRemoval,
    toolchainService: tools,
    settingsService: _Settings(signingConfig),
  )..aab = AabFileInfo(file: File('test.aab'), sizeBytes: 100);
  await tester.pumpWidget(AabInstallerApp(controller: controller));
  if (settle) await tester.pumpAndSettle();
  return installer;
}

Finder get _aliasInput => find.widgetWithText(TextField, 'Keystore 别名');

TextField _aliasField(WidgetTester tester) =>
    tester.widget<TextField>(_aliasInput);

void main() {
  testWidgets('automatically scans and selects an authorized device on launch',
      (tester) async {
    final scan = Completer<List<AndroidDevice>>();
    var scanCount = 0;
    await _openHome(
      tester,
      settle: false,
      detectDevices: () {
        scanCount++;
        return scan.future;
      },
    );
    await tester.pump();
    expect(find.text('正在检测设备…'), findsOneWidget);
    expect(scanCount, 1);

    const phone =
        AndroidDevice(serial: 'test-pixel', model: 'Pixel', state: 'device');
    scan.complete([
      const AndroidDevice(serial: 'unauthorized-phone', state: 'unauthorized'),
      phone,
    ]);
    await tester.pumpAndSettle();
    expect(find.byTooltip('目标设备：Pixel'), findsOneWidget);
    expect(find.text('工具链就绪'), findsNothing);
  });

  testWidgets('each menu opening refreshes devices and keeps a valid selection',
      (tester) async {
    const phone =
        AndroidDevice(serial: 'phone', model: 'Pixel', state: 'device');
    const emulator = AndroidDevice(
        serial: 'emulator-5554', model: 'Emulator', state: 'device');
    const unauthorized =
        AndroidDevice(serial: 'no-auth', state: 'unauthorized');
    final scan = Completer<List<AndroidDevice>>();
    var scanCount = 0;
    await _openHome(tester, detectDevices: () {
      switch (++scanCount) {
        case 1:
          return Future.value([phone]);
        case 2:
          return scan.future;
        case 3:
          return Future.value([phone, emulator]);
        default:
          return Future.value([phone]);
      }
    });

    await tester.tap(find.text('Pixel'));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 300));
    expect(scanCount, 2);
    expect(find.text('正在刷新设备…'), findsOneWidget);
    expect(find.byType(MenuItemButton), findsNothing);
    scan.complete([phone, emulator, unauthorized]);
    await tester.pumpAndSettle();
    final unavailable = tester.widget<MenuItemButton>(
      find.widgetWithText(MenuItemButton, 'no-auth'),
    );
    expect(unavailable.onPressed, isNull);
    await tester.tap(find.widgetWithText(MenuItemButton, 'Emulator'));
    await tester.pumpAndSettle();
    expect(find.byTooltip('目标设备：Emulator'), findsOneWidget);

    await tester.tap(find.text('Emulator'));
    await tester.pumpAndSettle();
    expect(scanCount, 3);
    expect(find.byTooltip('目标设备：Emulator'), findsOneWidget);
    await tester.tapAt(const Offset(50, 95));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Emulator'));
    await tester.pumpAndSettle();
    expect(scanCount, 4);
    expect(find.byTooltip('目标设备：Pixel'), findsOneWidget);
    expect(find.widgetWithText(MenuItemButton, 'Emulator'), findsNothing);
  });

  testWidgets('a startup scan failure can be retried from the menu',
      (tester) async {
    var scanCount = 0;
    await _openHome(tester, detectDevices: () async {
      if (++scanCount <= 2) throw const CommandExecutionException('adb 出错');
      return [];
    });
    expect(find.widgetWithText(AppBar, '设备检测失败'), findsOneWidget);
    await tester.tap(find.text('设备检测失败'));
    await tester.pumpAndSettle();
    expect(find.text('设备检测失败：adb 出错'), findsOneWidget);
    await tester.tapAt(const Offset(50, 95));
    await tester.pumpAndSettle();
    await tester.tap(find.text('设备检测失败'));
    await tester.pumpAndSettle();
    expect(scanCount, 3);
    expect(find.textContaining('未发现设备。'), findsOneWidget);
    expect(find.text('等待安装'), findsOneWidget);
  });

  for (final deviceDisappears in [false, true]) {
    testWidgets(
        'install buttons stay enabled during refresh '
        '(selected device disappears: $deviceDisappears)', (tester) async {
      const phone =
          AndroidDevice(serial: 'phone', model: 'Pixel', state: 'device');
      const emulator =
          AndroidDevice(serial: 'emulator', model: 'Emulator', state: 'device');
      final scan = Completer<List<AndroidDevice>>();
      var scanCount = 0;
      final installer = await _openHome(
        tester,
        signingConfig: const SigningConfig(mode: SigningMode.debug),
        detectDevices: () =>
            ++scanCount == 1 ? Future.value([phone]) : scan.future,
      );

      final primary = find.widgetWithText(FilledButton, '删除混淆映射后安装');
      final secondary = find.widgetWithText(OutlinedButton, '开始安装');
      expect(tester.getCenter(primary).dx,
          lessThan(tester.getCenter(secondary).dx));

      await tester.tap(find.text('Pixel'));
      await tester.pump();
      expect(find.text('正在刷新设备…'), findsOneWidget);
      expect(tester.widget<FilledButton>(primary).onPressed, isNotNull);
      expect(tester.widget<OutlinedButton>(secondary).onPressed, isNotNull);

      await tester.tapAt(const Offset(50, 95));
      await tester.pumpAndSettle();
      await tester.ensureVisible(secondary);
      await tester.tap(secondary);
      await tester.pumpAndSettle();
      expect(find.text('继续安装'), findsNothing);
      expect(installer.signingsUsed, isEmpty);
      expect(scanCount, 2);

      scan.complete(deviceDisappears ? [emulator] : [phone, emulator]);
      await tester.pumpAndSettle();
      if (deviceDisappears) {
        expect(find.text('目标设备已变化，请确认后重新开始安装。'), findsOneWidget);
        expect(find.text('继续安装'), findsNothing);
        expect(installer.signingsUsed, isEmpty);
      } else {
        await tester.tap(find.text('继续安装'));
        await tester.pumpAndSettle();
        expect(installer.signingsUsed.single.mode, SigningMode.debug);
      }
    });
  }

  testWidgets('custom signing is the default and has an inline drop target',
      (tester) async {
    await _openHome(tester);
    expect(find.text('AAB Installer'), findsOneWidget);
    final signing = tester.widget<SegmentedButton<SigningMode>>(
      find.byType(SegmentedButton<SigningMode>),
    );
    expect(signing.selected, {SigningMode.custom});
    expect(_aliasField(tester).controller!.text, isEmpty);
    final chooser = find.text('拖拽或点击选择 Keystore');
    final dropTarget =
        find.ancestor(of: chooser, matching: find.byType(DropTarget));
    expect(dropTarget, findsOneWidget);
    final aabTarget = find.ancestor(
      of: find.text('test.aab'),
      matching: find.byType(DropTarget),
    );
    expect(tester.getSize(dropTarget), tester.getSize(aabTarget));
    final clickArea = find.descendant(
      of: dropTarget,
      matching: find.byType(InkWell),
    );
    expect(tester.getRect(clickArea), tester.getRect(dropTarget));
    expect(tester.getTopLeft(chooser).dy,
        greaterThan(tester.getTopLeft(find.text('test.aab')).dy));
  });

  testWidgets('missing custom settings stop installation and link to the form',
      (tester) async {
    final installer = await _openHome(tester);
    final chooser = find.text('拖拽或点击选择 Keystore');
    final previousY = tester.getTopLeft(chooser).dy;
    await tester.tap(find.text('开始安装'));
    await tester.pumpAndSettle();
    expect(find.text('请完善自定义 Keystore 配置'), findsOneWidget);
    expect(find.text('请选择 Keystore 文件。'), findsOneWidget);
    await tester.tap(find.text('去配置'));
    await tester.pumpAndSettle();
    expect(find.byType(AlertDialog), findsNothing);
    expect(tester.getTopLeft(chooser).dy, lessThan(previousY));
    expect(installer.signingsUsed, isEmpty);
  });

  testWidgets('empty and whitespace-only aliases block custom installation',
      (tester) async {
    final installer = await _openHome(
      tester,
      signingConfig: const SigningConfig(
        keystorePath: 'test.jks',
        password: 'test-password',
      ),
    );
    tester.view.physicalSize = const Size(1000, 1000);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.resetPhysicalSize);
    addTearDown(tester.view.resetDevicePixelRatio);
    await tester.pumpAndSettle();

    for (final alias in ['', '   ']) {
      await tester.enterText(_aliasInput, alias);
      await tester.tap(find.text('开始安装'));
      await tester.pumpAndSettle();
      expect(find.text('请输入 Keystore 别名。'), findsOneWidget);
      expect(installer.signingsUsed, isEmpty);
      await tester.tap(find.text('去配置'));
      await tester.pumpAndSettle();
    }
  });

  testWidgets('debug signing only starts installation after confirmation',
      (tester) async {
    final installer = await _openHome(tester);
    await tester.tap(find.text('自动调试签名'));
    await tester.pumpAndSettle();
    final start = find.text('开始安装');
    await tester.tap(start);
    await tester.pumpAndSettle();
    expect(find.text('使用自动调试签名？'), findsOneWidget);
    expect(installer.signingsUsed, isEmpty);
    await tester.tap(find.text('取消'));
    await tester.pumpAndSettle();
    expect(installer.signingsUsed, isEmpty);

    await tester.tap(start);
    await tester.pumpAndSettle();
    await tester.tapAt(const Offset(5, 5));
    await tester.pumpAndSettle();
    expect(installer.signingsUsed, isEmpty);

    await tester.tap(start);
    await tester.pumpAndSettle();
    await tester.tap(find.text('继续安装'));
    await tester.pumpAndSettle();
    expect(installer.signingsUsed.single.mode, SigningMode.debug);
  });
}
