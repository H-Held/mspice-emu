// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! Child process helper (R5). The fake emulator is this test binary itself,
//! started with the filter `fake_emulator` and a mode word: no extra binary,
//! no switch in the product.

// clippy.toml covers only test functions, not their helpers.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod client;

use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use client::{Client, STEP};
use mspice_emu_bridge::child::{ChildProcess, require_files};
use mspice_emu_bridge::protocol::{Encoding, Endpoint, Message, Mode, PinInfo, TargetInfo};
use mspice_emu_bridge::session::{self, SessionEnd};
use mspice_emu_bridge::transport::{ListenSpec, Listener};
use mspice_emu_bridge::{Adapter, Error, Level, Script, ScriptedMcu, SimTime, Stop};

/// Acts only when started by the tests below with a mode word.
#[test]
fn fake_emulator() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|arg| arg == "fake-mode-exit3") {
        std::process::exit(3);
    }
    if let Some(path) = args.iter().find_map(|arg| arg.strip_prefix("fake-ready=")) {
        std::fs::write(path, "ready").unwrap();
        thread::sleep(Duration::from_secs(60));
        std::process::exit(0);
    }
}

fn fake(mode: &str) -> Result<ChildProcess, Error> {
    let exe = std::env::current_exe().unwrap();
    ChildProcess::start(&exe, ["--exact", "fake_emulator", "--nocapture", mode])
}

fn ready_file(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("mspice-emu-child-{}-{name}", std::process::id()));
    let _ = std::fs::remove_file(&dir);
    dir
}

/// `true` while a process with `pid` exists.
fn process_exists(pid: u32) -> bool {
    #[cfg(unix)]
    {
        std::process::Command::new("kill")
            .args(["-0", &pid.to_string()])
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap()
            .success()
    }
    #[cfg(windows)]
    {
        let output = std::process::Command::new("tasklist")
            .args(["/FI", &format!("PID eq {pid}"), "/NH", "/FO", "CSV"])
            .output()
            .unwrap();
        String::from_utf8_lossy(&output.stdout).contains(&format!("\"{pid}\""))
    }
}

/// Scripted microcontroller that owns an emulator child process.
struct ChildAdapter {
    inner: ScriptedMcu,
    _child: ChildProcess,
}

impl Adapter for ChildAdapter {
    fn pins(&self) -> &[String] {
        self.inner.pins()
    }
    fn now(&self) -> SimTime {
        self.inner.now()
    }
    fn level(&self, pin: &str) -> Result<Level, Error> {
        self.inner.level(pin)
    }
    fn advance(&mut self, until: SimTime) -> Result<Stop, Error> {
        self.inner.advance(until)
    }
}

/// Endpoint over a started fake emulator; returns address, session thread
/// and child pid.
fn serve_with_child(name: &str) -> (String, thread::JoinHandle<SessionEnd>, u32) {
    let ready = ready_file(name);
    let mut child = fake(&format!("fake-ready={}", ready.display())).unwrap();
    assert!(
        child.wait_ready(|| ready.is_file(), STEP).unwrap(),
        "fake emulator not ready"
    );
    let pid = child.id();
    assert!(process_exists(pid));
    let adapter = ChildAdapter {
        inner: ScriptedMcu::new(Script::parse("pin LED\nat 1000 LED high\n").unwrap()),
        _child: child,
    };
    let info = TargetInfo {
        id: "fake".to_string(),
        name: "Fake emulator".to_string(),
        resolution_ps: 1,
        pins: vec![PinInfo {
            name: "LED".to_string(),
            modes: vec![Mode::Out],
        }],
    };
    let mut endpoint = Endpoint::new(info, Box::new(adapter), Vec::new()).unwrap();
    let listener = Listener::bind(&ListenSpec::parse("tcp:127.0.0.1:0").unwrap()).unwrap();
    let spec = listener.spec().to_string();
    // The endpoint (and its child) is dropped when the session thread ends.
    let handle =
        thread::spawn(move || session::serve(&listener, Encoding::Json, &mut endpoint).unwrap());
    let _ = std::fs::remove_file(&ready);
    (spec, handle, pid)
}

fn assert_gone(pid: u32) {
    for _ in 0..200 {
        if !process_exists(pid) {
            return;
        }
        thread::sleep(Duration::from_millis(25));
    }
    panic!("process {pid} still running");
}

#[test]
fn child_is_killed_after_bye() {
    let (spec, handle, pid) = serve_with_child("bye");
    let mut client = Client::connect(&spec, Encoding::Json);
    client.hello();
    client.pinmap("fake", &["LED"]);
    assert_eq!(client.advance(5000).unwrap().len(), 2);
    client.bye();
    assert_eq!(handle.join().unwrap(), SessionEnd::Done);
    assert_gone(pid);
}

#[test]
fn child_is_killed_when_client_drops_during_advance() {
    let (spec, handle, pid) = serve_with_child("drop");
    let mut client = Client::connect(&spec, Encoding::Json);
    client.hello();
    client.pinmap("fake", &["LED"]);
    client.send(&Message::Advance { until: 500 });
    drop(client);
    assert_eq!(handle.join().unwrap(), SessionEnd::Lost);
    assert_eq!(
        Error::ConnectionLost.to_string(),
        "connection closed by the client without 'bye'"
    );
    assert_eq!(Error::ConnectionLost.code(), "EMU027");
    assert_gone(pid);
}

#[test]
fn child_errors_have_exact_text() {
    // Missing file: nothing started.
    let error = require_files("fake", "fake", &[Path::new("downloads/x.bin")]).unwrap_err();
    assert_eq!(
        format!("error {}: {error}", error.code()),
        "error EMU008: target 'fake' needs 'downloads/x.bin'; run scripts/fetch-fake.sh"
    );
    let exe = std::env::current_exe().unwrap();
    require_files("fake", "fake", &[&exe]).unwrap();

    // Program that does not exist.
    let missing = std::env::temp_dir().join("mspice-emu-no-such-program");
    let error = ChildProcess::start(&missing, ["x"]).unwrap_err();
    let text = format!("error {}: {error}", error.code());
    let prefix = format!("error EMU009: cannot start '{}': ", missing.display());
    assert!(
        text.starts_with(&prefix) && text.len() > prefix.len(),
        "{text}"
    );

    // Child exits with code 3 before the handshake.
    let mut child = fake("fake-mode-exit3").unwrap();
    let error = child.wait_ready(|| false, STEP).unwrap_err();
    assert_eq!(
        format!("error {}: {error}", error.code()),
        format!(
            "error EMU010: '{}' exited with code 3 before the handshake",
            exe.display()
        )
    );
}

#[test]
fn wait_ready_times_out_without_error() {
    let ready = ready_file("never");
    let other = ready.with_extension("other");
    let mut child = fake(&format!("fake-ready={}", other.display())).unwrap();
    let pid = child.id();
    assert!(
        !child
            .wait_ready(|| ready.is_file(), Duration::from_millis(300))
            .unwrap()
    );
    drop(child);
    assert_gone(pid);
    let _ = std::fs::remove_file(&other);
}
