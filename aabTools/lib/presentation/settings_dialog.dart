import 'package:file_picker/file_picker.dart';
import 'package:flutter/material.dart';

import '../application/installer_controller.dart';
import '../domain/models.dart';

class SettingsDialog extends StatefulWidget {
  const SettingsDialog({
    super.key,
    required this.controller,
    required this.themeMode,
    required this.onThemeChanged,
  });

  final InstallerController controller;
  final ThemeMode themeMode;
  final ValueChanged<ThemeMode> onThemeChanged;

  @override
  State<SettingsDialog> createState() => _SettingsDialogState();
}

class _SettingsDialogState extends State<SettingsDialog> {
  late ThemeMode _themeMode;
  String? _logDirectory;
  bool _cleaning = false;

  @override
  void initState() {
    super.initState();
    _themeMode = widget.themeMode;
    _logDirectory = widget.controller.logDirectory;
  }

  Future<void> _pickLogDirectory() async {
    final path = await FilePicker.platform.getDirectoryPath(
      dialogTitle: '选择日志目录',
      initialDirectory: _logDirectory,
    );
    if (path != null) {
      setState(() => _logDirectory = path);
    }
  }

  Future<void> _cleanTemporaryFiles() async {
    setState(() => _cleaning = true);
    final removed = await widget.controller.cleanupTemporaryFiles();
    if (mounted) {
      setState(() => _cleaning = false);
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(content: Text('已清理 $removed 个临时目录')),
      );
    }
  }

  @override
  Widget build(BuildContext context) {
    final controller = widget.controller;
    return AlertDialog(
      title: const Text('设置'),
      content: SizedBox(
        width: 560,
        child: SingleChildScrollView(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Text('主题', style: Theme.of(context).textTheme.titleMedium),
              const SizedBox(height: 8),
              SegmentedButton<ThemeMode>(
                segments: const [
                  ButtonSegment(
                    value: ThemeMode.light,
                    label: Text('浅色'),
                    icon: Icon(Icons.light_mode),
                  ),
                  ButtonSegment(
                    value: ThemeMode.dark,
                    label: Text('深色'),
                    icon: Icon(Icons.dark_mode),
                  ),
                  ButtonSegment(
                    value: ThemeMode.system,
                    label: Text('系统'),
                    icon: Icon(Icons.brightness_auto),
                  ),
                ],
                selected: {_themeMode},
                onSelectionChanged: (value) {
                  final mode = value.first;
                  setState(() => _themeMode = mode);
                  widget.onThemeChanged(mode);
                },
              ),
              const SizedBox(height: 24),
              Text('工具链', style: Theme.of(context).textTheme.titleMedium),
              const SizedBox(height: 8),
              ListTile(
                contentPadding: EdgeInsets.zero,
                leading: Icon(
                  controller.toolchain.isReady
                      ? Icons.check_circle
                      : Icons.warning_amber,
                ),
                title: Text(controller.toolchain.message),
                subtitle: Text(
                  'Java：${controller.toolchain.javaPath ?? '未找到'}\nadb：${controller.toolchain.adbPath ?? '未找到'}\nbundletool：${controller.toolchain.bundletoolPath ?? '未找到'}',
                ),
                trailing: OutlinedButton(
                  onPressed: controller.initialize,
                  child: const Text('重新检查'),
                ),
              ),
              const SizedBox(height: 24),
              Text('文件与清理', style: Theme.of(context).textTheme.titleMedium),
              const SizedBox(height: 8),
              ListTile(
                contentPadding: EdgeInsets.zero,
                leading: const Icon(Icons.folder_outlined),
                title: const Text('日志目录'),
                subtitle:
                    Text(_logDirectory ?? controller.effectiveLogDirectory),
                trailing: OutlinedButton(
                  onPressed: _pickLogDirectory,
                  child: const Text('选择'),
                ),
              ),
              ListTile(
                contentPadding: EdgeInsets.zero,
                leading: const Icon(Icons.cleaning_services_outlined),
                title: const Text('临时文件'),
                subtitle: const Text('清理安装过程中遗留的临时 APK 集合目录'),
                trailing: OutlinedButton(
                  onPressed: _cleaning ? null : _cleanTemporaryFiles,
                  child: Text(_cleaning ? '清理中…' : '立即清理'),
                ),
              ),
              const SizedBox(height: 16),
              Text('版本信息', style: Theme.of(context).textTheme.titleMedium),
              const SizedBox(height: 8),
              const Text('AAB Installer $applicationVersion'),
              Text('应用数据目录：${controller.dataDirectoryPath}'),
            ],
          ),
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(),
          child: const Text('关闭'),
        ),
        FilledButton(
          onPressed: () {
            controller.setLogDirectory(_logDirectory);
            Navigator.of(context).pop();
          },
          child: const Text('保存'),
        ),
      ],
    );
  }
}
