import 'package:flutter_test/flutter_test.dart';
import 'package:aab_installer/infrastructure/device_service.dart';

void main() {
  test('parses adb devices output', () {
    const output = '''List of devices attached
emulator-5554\tdevice product:sdk_gphone64_arm64 model:sdk_gphone64_arm64 device:emu64xa
R58M1234567\tunauthorized usb:1-1
''';

    final devices = DeviceService.parseDevices(output);

    expect(devices, hasLength(2));
    expect(devices.first.serial, 'emulator-5554');
    expect(devices.first.state, 'device');
    expect(devices.first.model, 'sdk_gphone64_arm64');
    expect(devices.last.state, 'unauthorized');
  });

  test('keeps offline devices unavailable for installation', () {
    final devices = DeviceService.parseDevices(
      'offline-device\toffline product:test model:Test device:test\n',
    );

    expect(devices.single.isReady, isFalse);
    expect(devices.single.state, 'offline');
  });
}
