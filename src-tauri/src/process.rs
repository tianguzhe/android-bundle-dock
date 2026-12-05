use std::{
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
pub struct Cancellation(Arc<AtomicBool>);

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
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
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
    mut on_line: impl FnMut(String),
) -> Result<()> {
    execute(command, failure, cancel, None, secrets, |_, line| {
        on_line(redact(&line, secrets))
    })
}

pub fn capture_stdout(command: Command, failure: &str, timeout: Duration) -> Result<String> {
    capture_stdout_with(command, failure, timeout, &Cancellation::default(), &[])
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
        |stream, line| {
            if matches!(stream, OutputStream::Stdout) {
                stdout.push_str(&line);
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

const POLL_INTERVAL: Duration = Duration::from_millis(35);

fn execute(
    mut command: Command,
    failure: &str,
    cancel: &Cancellation,
    timeout: Option<Duration>,
    secrets: &[&str],
    mut on_line: impl FnMut(OutputStream, String),
) -> Result<()> {
    cancel.check()?;
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| format!("无法启动 {}", command.get_program().to_string_lossy()))?;

    let (tx, rx) = mpsc::channel();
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
                    on_line(stream, line.to_owned());
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => output_closed = true,
                Err(mpsc::RecvTimeoutError::Timeout) => {}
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

    if outcome.is_err() {
        if status.is_none() {
            terminate(&mut child);
        } else if !output_closed {
            // A descendant can hold the inherited pipes after the parent exits.
            #[cfg(unix)]
            kill_group(child.id());
        }
    }
    outcome
}

fn read_lines(
    reader: impl Read + Send + 'static,
    stream: OutputStream,
    sender: mpsc::Sender<(OutputStream, Vec<u8>)>,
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

fn redact(line: &str, secrets: &[&str]) -> String {
    let mut line = line.to_owned();
    for secret in secrets {
        if !secret.is_empty() {
            line = line.replace(secret, "••••••");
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
