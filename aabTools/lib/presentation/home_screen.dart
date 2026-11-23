import 'dart:io';

import 'package:desktop_drop/desktop_drop.dart';
import 'package:file_picker/file_picker.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../application/installer_controller.dart';
import '../domain/models.dart';
import 'settings_dialog.dart';

class HomeScreen extends StatefulWidget {
  const HomeScreen({
    super.key,
    required this.controller,
    required this.themeMode,
    required this.onThemeChanged,
  });

  final InstallerController controller;
  final ThemeMode themeMode;
  final ValueChanged<ThemeMode> onThemeChanged;

  @override
  State<HomeScreen> createState() => _HomeScreenState();
}

class _HomeScreenState extends State<HomeScreen> {
  final _signingCardKey = GlobalKey();
  final _aliasController = TextEditingController();
  final _passwordController = TextEditingController();
  final _keyPasswordController = TextEditingController();
  SigningConfig? _loadedSigning;
  String? _keystorePath;
  bool _isDragging = false;
  bool _isDraggingKeystore = false;
  bool _checkingSigning = false;
  bool _savingSigning = false;
  bool _showPassword = false;
  bool _showKeyPassword = false;

  @override
  void initState() {
    super.initState();
    widget.controller.addListener(_loadSigningDraft);
    _loadSigningDraft();
  }

  @override
  void dispose() {
    widget.controller.removeListener(_loadSigningDraft);
    _aliasController.dispose();
    _passwordController.dispose();
    _keyPasswordController.dispose();
    super.dispose();
  }

  void _loadSigningDraft() {
    final config = widget.controller.signingConfig;
    final previous = _loadedSigning;
    _loadedSigning = config;
    if (previous == null || previous.keystorePath != config.keystorePath) {
      _keystorePath = config.keystorePath;
    }
    if (previous?.alias != config.alias) _aliasController.text = config.alias;
    if (previous?.password != config.password) {
      _passwordController.text = config.password ?? '';
    }
    if (previous?.effectiveKeyPassword != config.effectiveKeyPassword) {
      _keyPasswordController.text = config.effectiveKeyPassword ?? '';
    }
  }

  SigningConfig get _signingDraft => SigningConfig(
        mode: widget.controller.signingConfig.mode,
        keystorePath: _keystorePath,
        alias: _aliasController.text.trim(),
        password: _passwordController.text,
        keyPassword: _keyPasswordController.text,
      );

  Future<void> _pickKeystore() async {
    final result = await FilePicker.platform.pickFiles(
      dialogTitle: '选择 Keystore',
      type: FileType.any,
    );
    final path = result?.files.single.path;
    if (path != null) await _selectKeystore(path);
  }

  Future<void> _selectKeystore(String path) async {
    final exists = await File(path).exists();
    if (!mounted ||
        widget.controller.signingConfig.mode != SigningMode.custom ||
        widget.controller.isBusy ||
        _savingSigning ||
        _checkingSigning) {
      return;
    }
    if (!exists) {
      _showMessage('请选择一个可访问的 Keystore 文件。');
      return;
    }
    final saved = await widget.controller.loadSigningConfigForKeystore(path);
    if (!mounted) return;
    setState(() {
      _keystorePath = path;
      _aliasController.text = saved?.alias ?? '';
      _passwordController.text = saved?.password ?? '';
      _keyPasswordController.text = saved?.effectiveKeyPassword ?? '';
    });
  }

  void _showMessage(String text) {
    ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(text)));
  }

  Future<void> _changeSigningMode(SigningMode mode) async {
    setState(() => _savingSigning = true);
    try {
      await widget.controller.setSigningMode(mode);
    } catch (_) {
      if (mounted) _showMessage('无法保存签名方式，请重试。');
    } finally {
      if (mounted) setState(() => _savingSigning = false);
    }
  }

  Future<void> _saveSigning() async {
    setState(() => _savingSigning = true);
    try {
      await widget.controller.saveSigningConfig(_signingDraft);
      if (mounted) _showMessage('已保存签名配置。');
    } catch (_) {
      if (mounted) _showMessage('无法保存签名配置，请检查应用数据目录的写入权限。');
    } finally {
      if (mounted) setState(() => _savingSigning = false);
    }
  }

  Future<void> _startInstall() => _runInstall(removeMapping: false);

  Future<void> _startMappingRemovalInstall() =>
      _runInstall(removeMapping: true);

  Future<void> _runInstall({required bool removeMapping}) async {
    final controller = widget.controller;
    if (!controller.isInitialized ||
        controller.isBusy ||
        _savingSigning ||
        _checkingSigning) {
      return;
    }
    final device = controller.selectedDevice;
    if (controller.aab == null || device == null || !device.isReady) {
      _showMessage(controller.aab == null
          ? '请先选择 AAB 文件。'
          : '请先连接并选择一台已授权的 Android 设备。');
      return;
    }
    setState(() => _checkingSigning = true);
    try {
      if (controller.isScanningDevices) {
        await controller.refreshDevices();
        if (!mounted) return;
        if (controller.selectedDevice?.serial != device.serial) {
          _showMessage('目标设备已变化，请确认后重新开始安装。');
          return;
        }
      }
      final signing = await _prepareSigning();
      if (!mounted || signing == null) return;
      if (removeMapping) {
        await controller.removeMappingAndInstall(signing: signing);
      } else {
        await controller.install(signing: signing);
      }
    } finally {
      if (mounted) setState(() => _checkingSigning = false);
    }
  }

  Future<SigningConfig?> _prepareSigning() async {
    final controller = widget.controller;
    final signing = controller.signingConfig.mode == SigningMode.debug
        ? const SigningConfig(mode: SigningMode.debug)
        : _signingDraft;
    if (signing.mode == SigningMode.debug) {
      final confirmed = await showDialog<bool>(
        context: context,
        builder: (dialogContext) => AlertDialog(
          title: const Text('使用自动调试签名？'),
          content: const Text(
            '本次将使用本机调试密钥为 APK 签名。若设备上的同名应用使用其他签名，Android 会拒绝覆盖安装。',
          ),
          actions: [
            TextButton(
              autofocus: true,
              onPressed: () => Navigator.of(dialogContext).pop(false),
              child: const Text('取消'),
            ),
            FilledButton(
              onPressed: () => Navigator.of(dialogContext).pop(true),
              child: const Text('继续安装'),
            ),
          ],
        ),
      );
      return mounted && confirmed == true ? signing : null;
    }

    final issue = await controller.checkCustomSigning(signing);
    if (!mounted) return null;
    if (issue == null) return signing;
    final configure = await showDialog<bool>(
      context: context,
      builder: (dialogContext) => AlertDialog(
        title: const Text('请完善自定义 Keystore 配置'),
        content: Text(issue),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(dialogContext).pop(false),
            child: const Text('关闭'),
          ),
          FilledButton(
            onPressed: () => Navigator.of(dialogContext).pop(true),
            child: const Text('去配置'),
          ),
        ],
      ),
    );
    final cardContext = _signingCardKey.currentContext;
    if (configure == true && cardContext != null && cardContext.mounted) {
      await Scrollable.ensureVisible(cardContext);
    }
    return null;
  }

  Future<void> _pickFile() async {
    final result = await FilePicker.platform.pickFiles(
      type: FileType.custom,
      allowedExtensions: const ['aab'],
    );
    final path = result?.files.single.path;
    if (path != null) await widget.controller.selectAab(File(path));
  }

  Future<void> _exportLogs() async {
    final path = await FilePicker.platform.saveFile(
      dialogTitle: '导出安装日志',
      fileName: 'aab-install.log',
      initialDirectory: widget.controller.effectiveLogDirectory,
      type: FileType.custom,
      allowedExtensions: const ['log', 'txt'],
    );
    if (path == null) return;
    await widget.controller.exportLogs(File(path));
    widget.controller.setLogDirectory(File(path).parent.path);
    if (mounted) {
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(content: Text('日志已导出到 $path')),
      );
    }
  }

  Future<void> _copyLogs() async {
    await Clipboard.setData(ClipboardData(text: widget.controller.logsText));
    if (mounted) {
      ScaffoldMessenger.of(context).showSnackBar(
        const SnackBar(content: Text('日志已复制')),
      );
    }
  }

  @override
  Widget build(BuildContext context) {
    return AnimatedBuilder(
      animation: widget.controller,
      builder: (context, _) {
        final controller = widget.controller;
        return Scaffold(
          appBar: AppBar(
            toolbarHeight: 60,
            title: Row(
              children: [
                Image.asset(
                  'resources/branding/app_icon.png',
                  width: 40,
                  height: 40,
                ),
                const SizedBox(width: 8),
                const Flexible(
                    child:
                        Text('AAB Installer', overflow: TextOverflow.ellipsis)),
              ],
            ),
            actions: [
              _DeviceSelector(
                controller: controller,
                enabled: !controller.isBusy && !_checkingSigning,
              ),
              const SizedBox(width: 8),
              IconButton(
                tooltip: '切换主题',
                onPressed: () => widget.onThemeChanged(
                  Theme.of(context).brightness == Brightness.dark
                      ? ThemeMode.light
                      : ThemeMode.dark,
                ),
                icon: Icon(
                  Theme.of(context).brightness == Brightness.dark
                      ? Icons.light_mode_outlined
                      : Icons.dark_mode_outlined,
                ),
              ),
              IconButton(
                tooltip: '设置',
                onPressed: () => showDialog<void>(
                  context: context,
                  builder: (_) => SettingsDialog(
                    controller: controller,
                    themeMode: widget.themeMode,
                    onThemeChanged: widget.onThemeChanged,
                  ),
                ),
                icon: const Icon(Icons.settings_outlined),
              ),
              const SizedBox(width: 8),
            ],
          ),
          body: SafeArea(
            child: LayoutBuilder(
              builder: (context, constraints) {
                final wide =
                    constraints.maxWidth >= 740 && constraints.maxHeight >= 460;
                final inset = constraints.maxWidth >= 550 ? 24.0 : 14.0;
                final inputs = _buildInputPanel(context, controller);
                final actions = _buildInstallActions(controller);
                final progress = _buildProgressPanel(context, controller);
                final scrollPadding = EdgeInsets.all(inset);
                if (!wide) {
                  return Column(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: [
                      Expanded(
                        child: SingleChildScrollView(
                          padding: scrollPadding,
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.stretch,
                            children: [
                              inputs,
                              const SizedBox(height: 16),
                              SizedBox(height: 420, child: progress),
                            ],
                          ),
                        ),
                      ),
                      Padding(
                        padding: EdgeInsets.fromLTRB(inset, 0, inset, inset),
                        child: actions,
                      ),
                    ],
                  );
                }
                return Center(
                  child: ConstrainedBox(
                    constraints: const BoxConstraints(maxWidth: 1300),
                    child: Row(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      children: [
                        Expanded(
                          flex: 6,
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.stretch,
                            children: [
                              Expanded(
                                child: SingleChildScrollView(
                                  padding:
                                      EdgeInsets.fromLTRB(inset, inset, 0, 12),
                                  child: inputs,
                                ),
                              ),
                              Padding(
                                padding:
                                    EdgeInsets.fromLTRB(inset, 0, 0, inset),
                                child: actions,
                              ),
                            ],
                          ),
                        ),
                        Expanded(
                          flex: 5,
                          child:
                              Padding(padding: scrollPadding, child: progress),
                        ),
                      ],
                    ),
                  ),
                );
              },
            ),
          ),
        );
      },
    );
  }

  Widget _buildInputPanel(
      BuildContext context, InstallerController controller) {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        _buildDropArea(context, controller),
        const SizedBox(height: 14),
        _buildSigningCard(context, controller),
      ],
    );
  }

  Widget _buildInstallActions(InstallerController controller) {
    final enabled = controller.isInitialized &&
        !controller.isBusy &&
        !_checkingSigning &&
        !_savingSigning;
    final removeMapping = FilledButton.icon(
      onPressed: enabled ? _startMappingRemovalInstall : null,
      icon: const Icon(Icons.layers_clear_outlined),
      label: const Text('删除混淆映射后安装'),
    );
    final install = OutlinedButton.icon(
      onPressed: enabled ? _startInstall : null,
      icon: const Icon(Icons.install_mobile_outlined),
      label: const Text('开始安装'),
    );
    return Card(
      child: Padding(
        padding: const EdgeInsets.all(10),
        child: LayoutBuilder(
          builder: (context, constraints) {
            if (controller.isBusy) {
              return OutlinedButton.icon(
                onPressed: controller.cancel,
                icon: const Icon(Icons.stop_circle_outlined),
                label: const Text('取消操作'),
              );
            }
            if (constraints.maxWidth < 320) {
              return Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [removeMapping, const SizedBox(height: 6), install],
              );
            }
            return Row(
              children: [
                Expanded(flex: 6, child: removeMapping),
                const SizedBox(width: 8),
                Expanded(flex: 4, child: install),
              ],
            );
          },
        ),
      ),
    );
  }

  Widget _buildDropArea(BuildContext context, InstallerController controller) {
    final aab = controller.aab;
    final editable = !controller.isBusy && !_checkingSigning;
    return _Panel(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          const _SectionTitle(
              icon: Icons.inventory_2_outlined, title: 'AAB 文件'),
          const SizedBox(height: 12),
          DropTarget(
            enable: editable,
            onDragEntered: (_) => setState(() => _isDragging = true),
            onDragExited: (_) => setState(() => _isDragging = false),
            onDragDone: (detail) async {
              setState(() => _isDragging = false);
              if (editable && detail.files.isNotEmpty) {
                await controller.selectAab(File(detail.files.first.path));
              }
            },
            child: _FileTarget(
              icon: aab == null
                  ? Icons.upload_file_outlined
                  : Icons.description_outlined,
              title: aab?.name ?? '拖拽或点击选择 .aab 文件',
              subtitle: aab == null
                  ? null
                  : [aab.sizeLabel, aab.packageName, aab.versionName]
                      .whereType<String>()
                      .join(' · '),
              action:
                  aab == null ? Icons.add_rounded : Icons.swap_horiz_rounded,
              highlighted: _isDragging && editable,
              onTap: editable ? _pickFile : null,
            ),
          ),
        ],
      ),
    );
  }

  Widget _buildSigningCard(
      BuildContext context, InstallerController controller) {
    final config = controller.signingConfig;
    final editable = controller.isInitialized &&
        !controller.isBusy &&
        !_checkingSigning &&
        !_savingSigning;
    final theme = Theme.of(context);
    final keystore = _keystorePath;
    return _Panel(
      key: _signingCardKey,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          const _SectionTitle(icon: Icons.key_outlined, title: '签名方式'),
          const SizedBox(height: 12),
          SegmentedButton<SigningMode>(
            segments: const [
              ButtonSegment(
                value: SigningMode.debug,
                label: Text('自动调试签名'),
              ),
              ButtonSegment(
                value: SigningMode.custom,
                label: Text('自定义 Keystore'),
              ),
            ],
            showSelectedIcon: false,
            selected: {config.mode},
            onSelectionChanged:
                editable ? (value) => _changeSigningMode(value.single) : null,
          ),
          const SizedBox(height: 12),
          if (config.mode == SigningMode.debug)
            Text('首次安装时自动生成本机调试密钥。', style: theme.textTheme.bodySmall)
          else ...[
            DropTarget(
              enable: editable,
              onDragEntered: editable
                  ? (_) => setState(() => _isDraggingKeystore = true)
                  : null,
              onDragExited: (_) => setState(() => _isDraggingKeystore = false),
              onDragDone: (detail) {
                setState(() => _isDraggingKeystore = false);
                if (!editable) return;
                if (detail.files.length != 1) {
                  _showMessage('请拖入一个 Keystore 文件。');
                  return;
                }
                _selectKeystore(detail.files.single.path);
              },
              child: _FileTarget(
                icon: Icons.folder_open_outlined,
                title: keystore == null
                    ? '拖拽或点击选择 Keystore'
                    : File(keystore).uri.pathSegments.last,
                action: keystore == null
                    ? Icons.add_rounded
                    : Icons.swap_horiz_rounded,
                highlighted: _isDraggingKeystore && editable,
                onTap: editable ? _pickKeystore : null,
              ),
            ),
            const SizedBox(height: 12),
            TextField(
              controller: _aliasController,
              enabled: editable,
              decoration: const InputDecoration(labelText: 'Keystore 别名'),
            ),
            const SizedBox(height: 12),
            TextField(
              controller: _passwordController,
              enabled: editable,
              obscureText: !_showPassword,
              autocorrect: false,
              enableSuggestions: false,
              decoration: InputDecoration(
                labelText: 'Keystore 密码',
                suffixIcon: IconButton(
                  tooltip: _showPassword ? '隐藏密码' : '显示密码',
                  onPressed: editable
                      ? () => setState(() => _showPassword = !_showPassword)
                      : null,
                  icon: Icon(_showPassword
                      ? Icons.visibility_off_outlined
                      : Icons.visibility_outlined),
                ),
              ),
            ),
            const SizedBox(height: 12),
            TextField(
              controller: _keyPasswordController,
              enabled: editable,
              obscureText: !_showKeyPassword,
              autocorrect: false,
              enableSuggestions: false,
              decoration: InputDecoration(
                labelText: '别名私钥密码',
                suffixIcon: IconButton(
                  tooltip: _showKeyPassword ? '隐藏密码' : '显示密码',
                  onPressed: editable
                      ? () =>
                          setState(() => _showKeyPassword = !_showKeyPassword)
                      : null,
                  icon: Icon(_showKeyPassword
                      ? Icons.visibility_off_outlined
                      : Icons.visibility_outlined),
                ),
              ),
            ),
            Align(
              alignment: Alignment.centerRight,
              child: TextButton(
                onPressed: editable ? _saveSigning : null,
                child: const Text('保存签名配置'),
              ),
            ),
          ],
        ],
      ),
    );
  }

  Widget _buildProgressPanel(
      BuildContext context, InstallerController controller) {
    final theme = Theme.of(context);
    final colors = theme.colorScheme;
    final result = controller.result;
    final error = controller.errorMessage;
    final hasLogs = controller.logs.isNotEmpty;
    return _Panel(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          const _SectionTitle(icon: Icons.timeline_rounded, title: '安装进度'),
          const SizedBox(height: 16),
          Row(
            children: [
              Expanded(
                child: Text(controller.stage.label,
                    style: theme.textTheme.titleLarge),
              ),
              if (controller.isBusy)
                Text('${(controller.progress * 100).round()}%',
                    style: theme.textTheme.labelLarge),
            ],
          ),
          const SizedBox(height: 12),
          ClipRRect(
            borderRadius: BorderRadius.circular(6),
            child: LinearProgressIndicator(
                value: controller.progress, minHeight: 6),
          ),
          if (error != null || result != null) ...[
            const SizedBox(height: 12),
            _StatusNote(
              icon: Icon(
                  error == null
                      ? Icons.check_circle_outline
                      : Icons.error_outline,
                  size: 18),
              text: error ??
                  [
                    result?.packageName,
                    result?.versionName,
                    result?.device.displayName
                  ].whereType<String>().join(' · '),
              isError: error != null,
              maxLines: 3,
            ),
          ],
          const SizedBox(height: 12),
          Divider(color: colors.outlineVariant),
          Row(
            children: [
              Expanded(child: Text('实时日志', style: theme.textTheme.titleSmall)),
              IconButton(
                tooltip: '复制日志',
                onPressed: hasLogs ? _copyLogs : null,
                icon: const Icon(Icons.copy_outlined, size: 18),
              ),
              IconButton(
                tooltip: '导出日志',
                onPressed: hasLogs ? _exportLogs : null,
                icon: const Icon(Icons.download_outlined, size: 20),
              ),
              IconButton(
                tooltip: '清空日志',
                onPressed: hasLogs ? controller.clearLogs : null,
                icon: const Icon(Icons.delete_outline_rounded, size: 20),
              ),
            ],
          ),
          const SizedBox(height: 6),
          Expanded(child: _LogView(lines: controller.logs)),
        ],
      ),
    );
  }
}

class _Panel extends StatelessWidget {
  const _Panel({super.key, required this.child});

  final Widget child;

  @override
  Widget build(BuildContext context) => Card(
        child: Padding(padding: const EdgeInsets.all(16), child: child),
      );
}

class _SectionTitle extends StatelessWidget {
  const _SectionTitle({required this.icon, required this.title});

  final IconData icon;
  final String title;

  @override
  Widget build(BuildContext context) => Row(
        children: [
          _IconTile(icon: icon),
          const SizedBox(width: 10),
          Expanded(
            child: Text(title, style: Theme.of(context).textTheme.titleMedium),
          ),
        ],
      );
}

class _IconTile extends StatelessWidget {
  const _IconTile({required this.icon});

  final IconData icon;

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    return Container(
      width: 36,
      height: 36,
      decoration: BoxDecoration(
        color: colors.primaryContainer,
        borderRadius: BorderRadius.circular(10),
      ),
      child: Icon(icon, size: 20, color: colors.onPrimaryContainer),
    );
  }
}

class _FileTarget extends StatelessWidget {
  const _FileTarget({
    required this.icon,
    required this.title,
    required this.action,
    required this.highlighted,
    required this.onTap,
    this.subtitle,
  });

  final IconData icon;
  final String title;
  final IconData action;
  final bool highlighted;
  final VoidCallback? onTap;
  final String? subtitle;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final colors = theme.colorScheme;
    final shape = RoundedRectangleBorder(
      borderRadius: BorderRadius.circular(10),
      side: BorderSide(
          color: highlighted ? colors.primary : colors.outlineVariant),
    );
    return Material(
      color: highlighted ? colors.primaryContainer : colors.surfaceContainerLow,
      shape: shape,
      clipBehavior: Clip.antiAlias,
      child: InkWell(
        onTap: onTap,
        child: Container(
          constraints: const BoxConstraints(minHeight: 64),
          padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 10),
          child: Row(
            children: [
              Icon(icon, size: 25, color: colors.primary),
              const SizedBox(width: 12),
              Expanded(
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(title,
                        style: theme.textTheme.titleSmall,
                        maxLines: 2,
                        overflow: TextOverflow.ellipsis),
                    if (subtitle != null) ...[
                      const SizedBox(height: 4),
                      Text(subtitle!,
                          style: theme.textTheme.bodySmall
                              ?.copyWith(color: colors.onSurfaceVariant),
                          maxLines: 2,
                          overflow: TextOverflow.ellipsis),
                    ],
                  ],
                ),
              ),
              const SizedBox(width: 8),
              Icon(action, size: 18, color: colors.onSurfaceVariant),
            ],
          ),
        ),
      ),
    );
  }
}

class _StatusNote extends StatelessWidget {
  const _StatusNote(
      {required this.icon,
      required this.text,
      this.isError = false,
      this.maxLines});

  final Widget icon;
  final String text;
  final bool isError;
  final int? maxLines;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final colors = theme.colorScheme;
    final foreground =
        isError ? colors.onErrorContainer : colors.onSurfaceVariant;
    return Container(
      padding: const EdgeInsets.all(10),
      decoration: BoxDecoration(
        color: isError ? colors.errorContainer : colors.surfaceContainerLow,
        borderRadius: BorderRadius.circular(10),
      ),
      child: Row(
        children: [
          IconTheme.merge(data: IconThemeData(color: foreground), child: icon),
          const SizedBox(width: 8),
          Expanded(
            child: Text(text,
                style: theme.textTheme.bodySmall?.copyWith(color: foreground),
                maxLines: maxLines,
                overflow: maxLines == null ? null : TextOverflow.ellipsis),
          ),
        ],
      ),
    );
  }
}

class _DeviceSelector extends StatelessWidget {
  const _DeviceSelector({required this.controller, required this.enabled});

  final InstallerController controller;
  final bool enabled;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final colors = theme.colorScheme;
    final selected = controller.selectedDevice;
    final scanning = controller.isScanningDevices || !controller.isInitialized;
    final scanError = controller.deviceScanError;
    final windowWidth = MediaQuery.sizeOf(context).width;
    final buttonWidth = windowWidth >= 440 ? 192.0 : 144.0;
    final menuWidth = (windowWidth - 24).clamp(0.0, 288.0).toDouble();
    final label = selected?.displayName ??
        (scanning
            ? '正在检测设备…'
            : scanError != null
                ? '设备检测失败'
                : controller.devices.isEmpty
                    ? '未连接设备'
                    : '无可用设备');

    return MenuAnchor(
      onOpen: controller.refreshDevices,
      alignmentOffset: Offset(buttonWidth - menuWidth, 4),
      crossAxisUnconstrained: false,
      style: MenuStyle(
        minimumSize: WidgetStatePropertyAll(Size(menuWidth, 0)),
        maximumSize: WidgetStatePropertyAll(Size(menuWidth, 360)),
        padding: const WidgetStatePropertyAll(EdgeInsets.all(6)),
        shape: WidgetStatePropertyAll(
          RoundedRectangleBorder(borderRadius: BorderRadius.circular(12)),
        ),
        side: WidgetStatePropertyAll(BorderSide(color: colors.outlineVariant)),
      ),
      builder: (context, menu, _) => SizedBox(
        width: buttonWidth,
        child: Tooltip(
          message: selected == null ? '目标设备' : '目标设备：$label',
          child: OutlinedButton(
            onPressed: !enabled
                ? null
                : () {
                    if (menu.isOpen) {
                      menu.close();
                    } else {
                      menu.open();
                    }
                  },
            style: OutlinedButton.styleFrom(
              backgroundColor: colors.surfaceContainerLow,
              foregroundColor: colors.onSurface,
              padding: const EdgeInsets.symmetric(horizontal: 10),
              minimumSize: const Size(0, 36),
              shape: RoundedRectangleBorder(
                  borderRadius: BorderRadius.circular(9)),
            ),
            child: Row(
              children: [
                Icon(
                  Icons.devices_outlined,
                  size: 18,
                  color: selected == null ? null : colors.primary,
                ),
                const SizedBox(width: 8),
                Expanded(child: Text(label, overflow: TextOverflow.ellipsis)),
                const SizedBox(width: 6),
                Icon(
                  menu.isOpen
                      ? Icons.expand_less_rounded
                      : Icons.expand_more_rounded,
                  size: 18,
                ),
              ],
            ),
          ),
        ),
      ),
      menuChildren: [
        if (scanning)
          const _StatusNote(
            icon: SizedBox.square(
              dimension: 16,
              child: CircularProgressIndicator(strokeWidth: 2),
            ),
            text: '正在刷新设备…',
          )
        else if (scanError != null)
          _StatusNote(
            icon: const Icon(Icons.error_outline_rounded, size: 18),
            text: scanError,
            isError: true,
          )
        else if (controller.devices.isEmpty)
          const _StatusNote(
            icon: Icon(Icons.usb_off_rounded, size: 18),
            text: '未发现设备。连接 Android 设备并开启 USB 调试后，重新展开菜单。',
          )
        else
          for (final device in controller.devices)
            MenuItemButton(
              onPressed: enabled && device.isReady
                  ? () => controller.setDevice(device)
                  : null,
              leadingIcon: Icon(
                selected?.serial == device.serial
                    ? Icons.check_rounded
                    : Icons.android_rounded,
                size: 18,
              ),
              child: Padding(
                padding: const EdgeInsets.symmetric(vertical: 6),
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(device.displayName, overflow: TextOverflow.ellipsis),
                    if (!device.isReady || device.displayName != device.serial)
                      Text(
                        device.isReady
                            ? device.serial
                            : switch (device.state) {
                                'unauthorized' => '未授权 · 请在手机上允许 USB 调试',
                                'offline' => '离线',
                                _ => device.state,
                              },
                        style: theme.textTheme.bodySmall
                            ?.copyWith(color: colors.onSurfaceVariant),
                        overflow: TextOverflow.ellipsis,
                      ),
                  ],
                ),
              ),
            ),
      ],
    );
  }
}

class _LogView extends StatelessWidget {
  const _LogView({required this.lines});

  final List<String> lines;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final colors = theme.colorScheme;
    return Container(
      decoration: BoxDecoration(
        color: colors.surfaceContainerLow,
        borderRadius: BorderRadius.circular(10),
        border: Border.all(color: colors.outlineVariant),
      ),
      padding: const EdgeInsets.all(12),
      child: lines.isEmpty
          ? Center(
              child: Column(
                mainAxisSize: MainAxisSize.min,
                children: [
                  Icon(Icons.terminal_rounded, color: colors.onSurfaceVariant),
                  const SizedBox(height: 8),
                  Text('操作日志会显示在这里', style: theme.textTheme.bodySmall),
                ],
              ),
            )
          : ListView.builder(
              itemCount: lines.length,
              itemBuilder: (_, index) => Padding(
                padding: const EdgeInsets.only(bottom: 4),
                child: SelectableText(
                  lines[index],
                  style: const TextStyle(
                      fontFamily: 'monospace', fontSize: 12, height: 1.4),
                ),
              ),
            ),
    );
  }
}
