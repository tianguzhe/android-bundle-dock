import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:aab_installer/infrastructure/command_runner.dart';

void main() {
  test('captures output and redacts sensitive values', () async {
    final runner = CommandRunnerService();
    final executable = Platform.isWindows ? 'cmd.exe' : '/bin/sh';
    final arguments = Platform.isWindows
        ? const ['/c', 'echo secret-value']
        : const ['-c', 'printf secret-value'];

    final result = await runner.run(
      executable,
      arguments,
      redactions: const ['secret-value'],
    );

    expect(result.succeeded, isTrue);
    expect(result.stdout, contains('••••••'));
    expect(result.stdout, isNot(contains('secret-value')));
  });

  test('preserves a non-zero process exit code', () async {
    final runner = CommandRunnerService();
    final executable = Platform.isWindows ? 'cmd.exe' : '/bin/sh';
    final arguments =
        Platform.isWindows ? const ['/c', 'exit 7'] : const ['-c', 'exit 7'];

    final result = await runner.run(executable, arguments);

    expect(result.exitCode, 7);
    expect(result.succeeded, isFalse);
  });
}
