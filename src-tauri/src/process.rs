use std::{
    borrow::Cow,
    io::{BufRead, BufReader, Read},
    path::Path,
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail};

#[derive(Clone, Default)]
pub struct Cancellation {
    cancelled: Arc<AtomicBool>,
    parent: Option<Arc<Cancellation>>,
}

#[derive(Debug)]
pub struct Cancelled;

impl std::fmt::Display for Cancelled {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("已取消当前操作")
    }
}

impl std::error::Error for Cancelled {}

impl Cancellation {
    pub fn request(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
            || self.parent.as_deref().is_some_and(Self::is_cancelled)
    }

    /// Creates a child token that observes this token's cancellation, while
    /// allowing subtasks to fail fast without cancelling the parent.
    pub fn child(&self) -> Self {
        Self {
            cancelled: Arc::new(AtomicBool::new(false)),
            parent: Some(Arc::new(self.clone())),
        }
    }

    pub fn check(&self) -> Result<()> {
        if self.is_cancelled() {
            return Err(Cancelled.into());
        }
        Ok(())
    }
}

pub fn command(path: &Path) -> Command {
    let mut command = Command::new(path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    command
}

pub fn run(
    command: Command,
    failure: &str,
    cancel: &Cancellation,
    secrets: &[&str],
    mut on_batch: impl FnMut(Vec<String>),
) -> Result<()> {
    let mut batch = Vec::new();
    let mut batch_started = Instant::now();
    execute(command, failure, cancel, None, secrets, |output| {
        if let Output::Line(_, line) = output {
            if batch.is_empty() {
                batch_started = Instant::now();
            }
            batch.push(redact(line, secrets).into_owned());
            if batch.len() < LOG_BATCH_SIZE && batch_started.elapsed() < LOG_BATCH_INTERVAL {
                return;
            }
        }
        if !batch.is_empty() {
            on_batch(std::mem::take(&mut batch));
        }
    })
}

pub fn capture_stdout_with(
    command: Command,
    failure: &str,
    timeout: Duration,
    cancellation: &Cancellation,
    secrets: &[&str],
) -> Result<String> {
    let mut stdout = String::new();
    execute(
        command,
        failure,
        cancellation,
        Some(timeout),
        secrets,
        |output| {
            if let Output::Line(OutputStream::Stdout, line) = output {
                stdout.push_str(line);
                stdout.push('\n');
            }
        },
    )?;
    Ok(stdout)
}

#[derive(Clone, Copy)]
enum OutputStream {
    Stdout,
    Stderr,
}

enum Output<'a> {
    Line(OutputStream, &'a str),
    Flush,
}

const POLL_INTERVAL: Duration = Duration::from_millis(35);
const LOG_BATCH_INTERVAL: Duration = Duration::from_millis(16);
const LOG_BATCH_SIZE: usize = 64;
const PIPE_QUEUE_SIZE: usize = 256;

fn execute(
    mut command: Command,
    failure: &str,
    cancel: &Cancellation,
    timeout: Option<Duration>,
    secrets: &[&str],
    mut on_output: impl FnMut(Output<'_>),
) -> Result<()> {
    cancel.check()?;
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| format!("无法启动 {}", command.get_program().to_string_lossy()))?;

    let (tx, rx) = mpsc::sync_channel(PIPE_QUEUE_SIZE);
    let stdout = child.stdout.take().expect("piped stdout");
    let stderr = child.stderr.take().expect("piped stderr");
    read_lines(stdout, OutputStream::Stdout, tx.clone());
    read_lines(stderr, OutputStream::Stderr, tx);
    let mut last_stderr = String::new();
    let mut last_stdout = String::new();
    let mut status = None;
    let mut output_closed = false;
    let started = Instant::now();

    let outcome = (|| {
        while status.is_none() || !output_closed {
            cancel.check()?;
            if timeout.is_some_and(|value| started.elapsed() >= value) {
                bail!("{failure}：命令执行超时");
            }
            if status.is_none() {
                status = child.try_wait()?;
            }
            if output_closed {
                if status.is_none() {
                    thread::sleep(POLL_INTERVAL);
                }
                continue;
            }
            match rx.recv_timeout(POLL_INTERVAL) {
                Ok((stream, bytes)) => {
                    let decoded = String::from_utf8_lossy(&bytes);
                    let line = decoded.trim_end_matches(['\r', '\n']);
                    match stream {
                        OutputStream::Stderr
                            if !line.trim().is_empty() && !line.trim_start().starts_with("at ") =>
                        {
                            last_stderr.clear();
                            last_stderr.push_str(line);
                        }
                        OutputStream::Stdout if !line.trim().is_empty() => {
                            last_stdout.clear();
                            last_stdout.push_str(line);
                        }
                        _ => {}
                    }
                    on_output(Output::Line(stream, line));
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    output_closed = true;
                    on_output(Output::Flush);
                }
                Err(mpsc::RecvTimeoutError::Timeout) => on_output(Output::Flush),
            }
        }
        cancel.check()?;
        let status = status.expect("waited for process status");
        if !status.success() {
            let detail = if last_stderr.is_empty() {
                &last_stdout
            } else {
                &last_stderr
            };
            if detail.is_empty() {
                bail!("{failure}（{status}）");
            }
            bail!("{failure}：{}", redact(detail, secrets));
        }
        Ok(())
    })();

    // Release any senders blocked on the bounded queue before killing the child.
    drop(rx);
    if outcome.is_err() {
        if status.is_none() {
            terminate(&mut child);
        } else if !output_closed {
            // A descendant can hold the inherited pipes after the parent exits.
            #[cfg(unix)]
            kill_group(child.id());
        }
    }
    on_output(Output::Flush);
    outcome
}

fn read_lines(
    reader: impl Read + Send + 'static,
    stream: OutputStream,
    sender: mpsc::SyncSender<(OutputStream, Vec<u8>)>,
) {
    thread::spawn(move || {
        let mut reader = BufReader::new(reader);
        loop {
            let mut line = Vec::new();
            match reader.read_until(b'\n', &mut line) {
                Ok(n) if n > 0 => {
                    if sender.send((stream, line)).is_err() {
                        break;
                    }
                }
                _ => break,
            }
        }
    });
}

fn redact<'a>(line: &'a str, secrets: &[&str]) -> Cow<'a, str> {
    let mut line = Cow::Borrowed(line);
    for secret in secrets {
        if !secret.is_empty() && line.contains(secret) {
            line = Cow::Owned(line.replace(secret, "••••••"));
        }
    }
    line
}

fn terminate(child: &mut Child) {
    #[cfg(unix)]
    kill_group(child.id());
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(unix)]
fn kill_group(id: u32) {
    // Every command starts in its own group so cancellation reaches adb subprocesses.
    unsafe { libc::kill(-(id as libc::pid_t), libc::SIGKILL) };
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn delivers_the_last_log_batch_on_failure_and_redacts_secrets() {
        let mut fixture = command(Path::new("/bin/sh"));
        fixture.args([
            "-c",
            "printf 'first\nsecond\n'; printf 'failed with test-secret\n' >&2; exit 1",
        ]);
        let mut lines = Vec::new();
        let error = run(
            fixture,
            "fixture failed",
            &Cancellation::default(),
            &["test-secret"],
            |batch| lines.extend(batch),
        )
        .unwrap_err();

        assert_eq!(lines.len(), 3);
        let first = lines.iter().position(|line| line == "first");
        let second = lines.iter().position(|line| line == "second");
        assert!(
            first
                .zip(second)
                .is_some_and(|(first, second)| first < second)
        );
        assert!(lines.iter().any(|line| line == "failed with ••••••"));
        assert_eq!(error.to_string(), "fixture failed：failed with ••••••");
    }

    #[test]
    fn child_cancellation_propagates_from_parent_without_mutating_parent() {
        let parent = Cancellation::default();
        let child_a = parent.child();
        let child_b = parent.child();

        child_a.request();
        assert!(child_a.is_cancelled());
        assert!(!parent.is_cancelled());
        assert!(!child_b.is_cancelled());

        parent.request();
        assert!(child_b.is_cancelled());
    }
}
