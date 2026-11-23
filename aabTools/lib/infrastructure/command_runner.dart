import 'dart:async';
import 'dart:convert';
import 'dart:io';

typedef CommandLineCallback = void Function(String line);

class CommandResult {
  const CommandResult({
    required this.exitCode,
    required this.stdout,
    required this.stderr,
  });

  final int exitCode;
  final String stdout;
  final String stderr;

  bool get succeeded => exitCode == 0;
}

class CommandExecutionException implements Exception {
  const CommandExecutionException(this.message);

  final String message;

  @override
  String toString() => message;
}

class CommandCancelledException extends CommandExecutionException {
  const CommandCancelledException() : super('已取消当前操作');
}

class CommandRunnerService {
  Process? _activeProcess;
  bool _cancelRequested = false;

  Future<CommandResult> run(
    String executable,
    List<String> arguments, {
    CommandLineCallback? onOutput,
    CommandLineCallback? onError,
    Iterable<String> redactions = const [],
    Duration? timeout,
    Map<String, String>? environment,
  }) async {
    if (_activeProcess != null) {
      throw const CommandExecutionException('已有命令正在执行');
    }

    final valuesToRedact =
        redactions.where((value) => value.isNotEmpty).toList();
    Process process;
    try {
      process = await Process.start(
        executable,
        arguments,
        runInShell: Platform.isWindows,
        environment: environment == null
            ? null
            : <String, String>{...Platform.environment, ...environment},
      );
      _activeProcess = process;
      _cancelRequested = false;

      final stdoutLines = <String>[];
      final stderrLines = <String>[];
      final stdoutFuture = process.stdout
          .transform(utf8.decoder)
          .transform(const LineSplitter())
          .forEach((line) {
        final safeLine = _redact(line, valuesToRedact);
        stdoutLines.add(safeLine);
        onOutput?.call(safeLine);
      });
      final stderrFuture = process.stderr
          .transform(utf8.decoder)
          .transform(const LineSplitter())
          .forEach((line) {
        final safeLine = _redact(line, valuesToRedact);
        stderrLines.add(safeLine);
        onError?.call(safeLine);
      });

      int exitCode;
      try {
        exitCode = timeout == null
            ? await process.exitCode
            : await process.exitCode.timeout(timeout);
      } on TimeoutException {
        _cancelRequested = true;
        process.kill(ProcessSignal.sigterm);
        throw const CommandExecutionException('命令执行超时');
      }
      await Future.wait([stdoutFuture, stderrFuture]);
      if (_cancelRequested) throw const CommandCancelledException();
      return CommandResult(
        exitCode: exitCode,
        stdout: stdoutLines.join('\n'),
        stderr: stderrLines.join('\n'),
      );
    } on ProcessException catch (error) {
      throw CommandExecutionException('无法启动 $executable：${error.message}');
    } finally {
      _activeProcess = null;
      _cancelRequested = false;
    }
  }

  void cancel() {
    final process = _activeProcess;
    if (process == null) return;
    _cancelRequested = true;
    process.kill(ProcessSignal.sigterm);
  }

  String _redact(String value, Iterable<String> redactions) {
    var result = value;
    for (final secret in redactions) {
      result = result.replaceAll(secret, '••••••');
    }
    return result;
  }
}
