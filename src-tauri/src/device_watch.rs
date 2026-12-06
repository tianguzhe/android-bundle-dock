use std::{io::Read, path::Path, process::Stdio, sync::mpsc, thread, time::Duration};

use anyhow::{Result, ensure};

use crate::{
    process::{self, Cancellation},
    tools::{self, Device},
};

const RETRY_INTERVAL: Duration = Duration::from_secs(2);
const CANCEL_POLL: Duration = Duration::from_millis(100);

pub fn watch(adb: &Path, cancellation: &Cancellation, mut emit: impl FnMut(Result<Vec<Device>>)) {
    while !cancellation.is_cancelled() {
        let _ = track(adb, cancellation, &mut emit);
        if cancellation.is_cancelled() {
            break;
        }
        // Older ADB clients can lack track-devices. Poll while retrying the subscription.
        let snapshot = tools::scan_devices_with(adb, cancellation);
        if cancellation.is_cancelled() {
            break;
        }
        emit(snapshot);
        for _ in 0..RETRY_INTERVAL.as_millis() / CANCEL_POLL.as_millis() {
            if cancellation.is_cancelled() {
                return;
            }
            thread::sleep(CANCEL_POLL);
        }
    }
}

fn track(
    adb: &Path,
    cancellation: &Cancellation,
    emit: &mut impl FnMut(Result<Vec<Device>>),
) -> Result<()> {
    let mut child = process::command(adb)
        .args(["track-devices", "-l"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut stdout = child.stdout.take().expect("piped adb stdout");
    let (sender, receiver) = mpsc::channel();
    let reader = thread::spawn(move || {
        loop {
            let snapshot = read_snapshot(&mut stdout);
            let ended = snapshot.is_err();
            if sender.send(snapshot).is_err() || ended {
                break;
            }
        }
    });

    let result = loop {
        if let Err(error) = cancellation.check() {
            break Err(error);
        }
        match receiver.recv_timeout(CANCEL_POLL) {
            Ok(Ok(devices)) if !cancellation.is_cancelled() => emit(Ok(devices)),
            Ok(Ok(_)) => break Err(crate::process::Cancelled.into()),
            Ok(Err(error)) => break Err(error),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break Ok(()),
        }
    };

    let _ = child.kill();
    let _ = child.wait();
    drop(receiver);
    let _ = reader.join();
    result
}

// track-devices forwards ADB's four hex length bytes followed by the full device list.
fn read_snapshot(reader: &mut impl Read) -> Result<Vec<Device>> {
    let mut header = [0; 4];
    reader.read_exact(&mut header)?;
    ensure!(
        header.iter().all(u8::is_ascii_hexdigit),
        "ADB 返回了无效的设备列表长度"
    );
    let length = usize::from_str_radix(std::str::from_utf8(&header)?, 16)?;
    let mut snapshot = vec![0; length];
    reader.read_exact(&mut snapshot)?;
    Ok(tools::parse_devices(&String::from_utf8_lossy(&snapshot)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_connection_authorization_and_disconnection_frames() -> Result<()> {
        let unauthorized = b"pixel\tunauthorized\n";
        let ready = b"pixel\tdevice usb:1 model:Pixel_Fold\n";
        let frames = [
            format!("{:04x}", unauthorized.len()).as_bytes(),
            unauthorized,
            format!("{:04x}", ready.len()).as_bytes(),
            ready,
            b"0000",
        ]
        .concat();
        let cursor = &mut frames.as_slice();
        assert!(!read_snapshot(cursor)?[0].ready());
        let connected = read_snapshot(cursor)?;
        assert!(connected[0].ready());
        assert_eq!(connected[0].model.as_deref(), Some("Pixel_Fold"));
        assert!(read_snapshot(cursor)?.is_empty());
        assert_eq!(
            read_snapshot(cursor)
                .unwrap_err()
                .downcast::<std::io::Error>()?
                .kind(),
            std::io::ErrorKind::UnexpectedEof
        );
        Ok(())
    }
}
