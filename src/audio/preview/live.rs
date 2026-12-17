//! Parse only explicitly requested stdin pipe input, outside the DSP loop.
use super::{Knob, MAX_EDITS};
use crate::model::Object;
use rustix::fs::{FileType, fstat};
#[cfg(target_os = "linux")]
use rustix::fs::{Mode, OFlags, open};
use serde::Deserialize;
use std::{
    fs::File,
    io::{self, Read},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, SyncSender, sync_channel},
    },
    thread,
    time::{Duration, Instant},
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Change {
    pub param: Knob,
    pub value: f64,
}

type Message = Result<(Instant, Change), String>;
pub(super) type Inbox = Receiver<Message>;

struct Stop<'a>(&'a AtomicBool);

impl Drop for Stop<'_> {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

fn pipe() -> Result<File, String> {
    let original = fstat(io::stdin()).map_err(|e| e.to_string())?;
    if FileType::from_raw_mode(original.st_mode) != FileType::Fifo {
        return Err("live preview requires a dedicated stdin pipe".into());
    }
    reopen(&original)
}

/// Linux: a separate open file description for the same pipe, nonblocking, so
/// the caller's flags never change.
#[cfg(target_os = "linux")]
fn reopen(original: &rustix::fs::Stat) -> Result<File, String> {
    let fd = open(
        "/proc/self/fd/0",
        OFlags::RDONLY | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(|e| format!("nonblocking stdin pipe: {e}"))?;
    let copy = fstat(&fd).map_err(|e| e.to_string())?;
    if (original.st_dev, original.st_ino) != (copy.st_dev, copy.st_ino) {
        return Err("stdin changed while preparing live preview".into());
    }
    Ok(fd.into())
}

/// Elsewhere (macOS) /dev/fd/0 would share the caller's file description, so
/// setting it nonblocking would change the caller's flags. Keep a blocking
/// duplicate and only read once `readable` says a read cannot block.
#[cfg(not(target_os = "linux"))]
fn reopen(_: &rustix::fs::Stat) -> Result<File, String> {
    use std::os::fd::AsFd;
    let fd = io::stdin()
        .as_fd()
        .try_clone_to_owned()
        .map_err(|e| format!("stdin pipe: {e}"))?;
    Ok(fd.into())
}

/// Data or the end of input is waiting on a dedicated pipe, so a read returns
/// at once. Waits at most half a millisecond, like the Linux reader's sleep.
#[cfg(any(test, not(target_os = "linux")))]
fn readable(input: &File) -> io::Result<bool> {
    use rustix::event::{PollFd, PollFlags, Timespec, poll};
    let mut fds = [PollFd::new(input, PollFlags::IN)];
    let wait = Timespec {
        tv_sec: 0,
        tv_nsec: 500_000,
    };
    match poll(&mut fds, Some(&wait)) {
        Ok(n) => Ok(n > 0),
        Err(rustix::io::Errno::INTR) => Ok(false),
        Err(e) => Err(e.into()),
    }
}

fn read(mut input: File, tx: &SyncSender<Message>, stop: &AtomicBool) -> Result<(), String> {
    let mut batch = [0; 1024];
    let mut line = Vec::with_capacity(256);
    let mut count = 0;
    while !stop.load(Ordering::Acquire) {
        #[cfg(not(target_os = "linux"))]
        if !readable(&input).map_err(|e| format!("live input: {e}"))? {
            continue;
        }
        let n = match input.read(&mut batch) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_micros(500));
                continue;
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(format!("live input: {e}")),
        };
        let received = Instant::now();
        for &b in &batch[..n] {
            if b == b'\n' {
                count += 1;
                if count > MAX_EDITS {
                    return Err("live input exceeds 128 edits".into());
                }
                let Object(change) = serde_json::from_slice::<Object<Change>>(&line)
                    .map_err(|e| format!("invalid live edit {count}: {e}"))?;
                change.param.validate(change.value)?;
                tx.try_send(Ok((received, change)))
                    .map_err(|_| "live edit queue unavailable")?;
                line.clear();
            } else if line.len() == 256 {
                return Err("live edit exceeds 256 bytes".into());
            } else {
                line.push(b);
            }
        }
    }
    if !line.is_empty() {
        return Err("live edits must end with a newline".into());
    }
    Ok(())
}

pub(super) fn with_input<T>(
    enabled: bool,
    run: impl FnOnce(Option<&Inbox>) -> Result<T, String>,
) -> Result<T, String> {
    if !enabled {
        return run(None);
    }
    let input = pipe()?;
    let (tx, rx) = sync_channel(MAX_EDITS + 1);
    let stop = AtomicBool::new(false);
    thread::scope(|scope| {
        let reader = thread::Builder::new()
            .spawn_scoped(scope, || {
                if let Err(e) = read(input, &tx, &stop) {
                    let _ = tx.try_send(Err(e));
                }
            })
            .map_err(|e| format!("start preview reader: {e}"))?;
        let guard = Stop(&stop);
        let result = run(Some(&rx));
        drop(guard);
        reader.join().map_err(|_| "live preview reader failed")?;
        let output = result?;
        if let Ok(pending) = rx.try_recv() {
            pending?;
            return Err("live edit arrived after last block; no file written".into());
        }
        Ok(output)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// The macOS reader's wait, run on a real pipe here too.
    #[test]
    fn a_pipe_is_readable_only_with_data_or_at_its_end() {
        let (reader, mut writer) = io::pipe().unwrap();
        let reader = File::from(std::os::fd::OwnedFd::from(reader));
        assert!(!readable(&reader).unwrap());
        writer.write_all(b"{}\n").unwrap();
        assert!(readable(&reader).unwrap());
        let mut line = [0; 8];
        assert_eq!((&reader).read(&mut line).unwrap(), 3);
        assert!(!readable(&reader).unwrap());
        drop(writer);
        assert!(readable(&reader).unwrap());
        assert_eq!((&reader).read(&mut line).unwrap(), 0);
    }
}
