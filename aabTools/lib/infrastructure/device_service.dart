import '../domain/models.dart';
import 'command_runner.dart';

class DeviceService {
  const DeviceService(this._runner);

  final CommandRunnerService _runner;

  Future<List<AndroidDevice>> listDevices(String adbPath) async {
    final result = await _runner.run(
      adbPath,
      const ['devices', '-l'],
      timeout: const Duration(seconds: 15),
    );
    if (!result.succeeded) {
      throw CommandExecutionException(
        result.stderr.isEmpty ? 'adb 获取设备列表失败' : result.stderr,
      );
    }
    return parseDevices(result.stdout);
  }

  static List<AndroidDevice> parseDevices(String output) {
    final devices = <AndroidDevice>[];
    for (final line in output.split('\n')) {
      final trimmed = line.trim();
      if (trimmed.isEmpty || trimmed.startsWith('List of devices')) {
        continue;
      }
      final parts = trimmed.split(RegExp(r'\s+'));
      if (parts.length < 2) {
        continue;
      }
      final attributes = <String, String>{};
      for (final part in parts.skip(2)) {
        final separator = part.indexOf(':');
        if (separator > 0) {
          attributes[part.substring(0, separator)] = part.substring(
            separator + 1,
          );
        }
      }
      devices.add(
        AndroidDevice(
          serial: parts.first,
          state: parts[1],
          model: attributes['model'],
          product: attributes['product'],
        ),
      );
    }
    return devices;
  }
}
