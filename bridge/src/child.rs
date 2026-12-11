// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! Child process helper for emulator adapters (`EMU008` to `EMU010`).
//!
//! The child is killed and waited for when the helper is dropped: after
//! `bye`, a lost connection or an error no process stays behind.

use std::ffi::OsStr;
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, ExitStatus, Stdio};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::{Error, Stopper};

/// Checks that every file a target needs is there. Nothing is started.
///
/// `fetch` names the download script: `scripts/fetch-<fetch>.sh`.
pub fn require_files(target: &str, fetch: &str, files: &[&Path]) -> Result<(), Error> {
    // Found next to the program (package) or in `downloads/`; the text keeps
    // the `downloads/` path that names the fetch script (emu#018 R7).
    match files
        .iter()
        .find(|file| !crate::paths::resolve(&file.to_string_lossy()).is_file())
    {
        Some(missing) => Err(Error::MissingFile {
            target: target.to_string(),
            path: missing.display().to_string(),
            fetch: fetch.to_string(),
        }),
        None => Ok(()),
    }
}

/// A running emulator process.
///
/// The child sits behind a mutex so that [`ChildProcess::stopper`] can kill
/// it from another thread while this one waits for its output.
#[derive(Debug)]
pub struct ChildProcess {
    child: Arc<Mutex<Child>>,
    program: String,
}

fn lock(child: &Mutex<Child>) -> MutexGuard<'_, Child> {
    child.lock().unwrap_or_else(PoisonError::into_inner)
}

impl ChildProcess {
    /// Starts `program` with `args`. Stdin is closed; stdout and stderr are
    /// inherited.
    pub fn start<I, S>(program: &Path, args: I) -> Result<Self, Error>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        let name = program.display().to_string();
        let child = Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .spawn()
            .map_err(|error| Error::CannotStart {
                program: name.clone(),
                reason: error.to_string(),
            })?;
        Ok(Self {
            child: Arc::new(Mutex::new(child)),
            program: name,
        })
    }

    /// Starts `program` with `args`, all standard streams closed (Renode:
    /// stdout is the monitor, the protocol runs over TCP).
    pub fn start_quiet<I, S>(program: &Path, args: I) -> Result<Self, Error>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        let name = program.display().to_string();
        let child = Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| Error::CannotStart {
                program: name.clone(),
                reason: error.to_string(),
            })?;
        Ok(Self {
            child: Arc::new(Mutex::new(child)),
            program: name,
        })
    }

    /// Starts `program` with `args`, stdin and stdout as pipes for a line
    /// protocol; stderr is inherited.
    pub fn start_piped<I, S>(
        program: &Path,
        args: I,
    ) -> Result<(Self, ChildStdin, ChildStdout), Error>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        let name = program.display().to_string();
        let cannot = |reason: String| Error::CannotStart {
            program: name.clone(),
            reason,
        };
        let mut child = Command::new(program)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|error| cannot(error.to_string()))?;
        let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(cannot("no pipe to the child process".to_string()));
        };
        Ok((
            Self {
                child: Arc::new(Mutex::new(child)),
                program: name,
            },
            stdin,
            stdout,
        ))
    }

    /// OS process id.
    pub fn id(&self) -> u32 {
        lock(&self.child).id()
    }

    /// `EMU010` if the child has exited.
    pub fn check_running(&mut self) -> Result<(), Error> {
        match self.try_wait() {
            Ok(Some(status)) => Err(Error::ExitedEarly {
                program: self.program.clone(),
                code: status.code(),
            }),
            Ok(None) => Ok(()),
            Err(error) => Err(Error::CannotStart {
                program: self.program.clone(),
                reason: error.to_string(),
            }),
        }
    }

    /// Waits up to `timeout` for the child to exit. `Some(code)` after the
    /// exit (`code` `None`: ended by a signal), `None` if it still runs.
    pub fn wait_exit(&mut self, timeout: Duration) -> Option<Option<i32>> {
        let end = Instant::now() + timeout;
        loop {
            match self.try_wait() {
                Ok(Some(status)) => return Some(status.code()),
                Ok(None) if Instant::now() < end => {
                    std::thread::sleep(Duration::from_millis(5));
                }
                _ => return None,
            }
        }
    }

    fn try_wait(&self) -> std::io::Result<Option<ExitStatus>> {
        lock(&self.child).try_wait()
    }

    /// Kills the child from another thread, e.g. when the client is gone
    /// during a long run (emu#006 C2). The waiting thread then reads the end
    /// of the child's output.
    pub fn stopper(&self) -> Stopper {
        let child = Arc::clone(&self.child);
        Box::new(move || {
            let _ = lock(&child).kill();
        })
    }

    /// Polls `ready` until it returns `true` (handshake done) or `timeout`
    /// passes. `Ok(false)`: timeout, child still running; the caller
    /// decides. `EMU010` if the child exits first.
    pub fn wait_ready(
        &mut self,
        mut ready: impl FnMut() -> bool,
        timeout: Duration,
    ) -> Result<bool, Error> {
        let end = Instant::now() + timeout;
        loop {
            self.check_running()?;
            if ready() {
                return Ok(true);
            }
            if Instant::now() >= end {
                return Ok(false);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

impl Drop for ChildProcess {
    fn drop(&mut self) {
        // Already exited: kill fails, wait reaps it.
        let mut child = lock(&self.child);
        let _ = child.kill();
        let _ = child.wait();
    }
}
