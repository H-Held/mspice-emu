// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! Helpers for the hygiene tests: temporary folders and running the binary.

// clippy.toml covers only test functions, not their helpers.
#![allow(dead_code, clippy::unwrap_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// Temporary folder, removed on drop. Standard library only.
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new(name: &str) -> Self {
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "mspice-emu-hygiene-{}-{name}-{number}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    /// Writes `bytes` to `rel`, making parent folders.
    pub fn file(&self, rel: &str, bytes: impl AsRef<[u8]>) -> PathBuf {
        let path = self.0.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, bytes).unwrap();
        path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Runs `program` with `args` in `cwd`. Kills it and fails after 30 s.
pub fn run_in(program: &Path, args: &[&str], cwd: &Path) -> Output {
    let mut child = Command::new(program)
        .args(args)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let start = Instant::now();
    while child.try_wait().unwrap().is_none() {
        if start.elapsed() > Duration::from_secs(30) {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("timeout: {program:?} {args:?}");
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    child.wait_with_output().unwrap()
}

/// Runs `mspice-emu-hygiene` with `args`.
pub fn hygiene(args: &[&str]) -> Output {
    run_in(
        Path::new(env!("CARGO_BIN_EXE_mspice-emu-hygiene")),
        args,
        &std::env::temp_dir(),
    )
}

/// Exit code, stdout and stderr of a finished process.
pub fn outcome(output: Output) -> (Option<i32>, String, String) {
    (
        output.status.code(),
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap(),
    )
}

/// Runs `check <dir>`; returns exit code, stdout, stderr.
pub fn check(dir: &Path) -> (Option<i32>, String, String) {
    outcome(hygiene(&["check", dir.to_str().unwrap()]))
}

/// Asserts exit 1, empty stdout and exactly `lines` on stderr.
#[track_caller]
pub fn assert_findings(dir: &Path, lines: &[&str]) {
    let (code, stdout, stderr) = check(dir);
    let expected: String = lines.iter().map(|line| format!("{line}\n")).collect();
    assert_eq!(stderr, expected);
    assert_eq!(stdout, "");
    assert_eq!(code, Some(1));
}

/// Asserts exit 0 and `hygiene: ok (<files> files)`.
#[track_caller]
pub fn assert_clean(dir: &Path, files: usize) {
    let (code, stdout, stderr) = check(dir);
    assert_eq!(stderr, "");
    assert_eq!(stdout, format!("hygiene: ok ({files} files)\n"));
    assert_eq!(code, Some(0));
}
