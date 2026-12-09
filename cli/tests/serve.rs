// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! `mspice-emu serve` as a process: transports, exit codes, error texts.

// clippy.toml covers only test functions, not their helpers.
#![allow(clippy::unwrap_used, clippy::panic)]

#[path = "../../bridge/tests/client/mod.rs"]
mod client;

use std::path::Path;
use std::process::{Child, Command, Stdio};
#[cfg(windows)]
use std::time::Duration;

mod common;

use client::{Client, STEP};
use common::{finish, spawn_in};
use mspice_emu_bridge::protocol::{Encoding, Message};

fn spawn(args: &[&str]) -> Child {
    spawn_in(Path::new("."), args)
}

/// Reads the `listening on <address>` line; returns the address.
fn listening(child: &mut Child) -> String {
    common::read_listening(child).unwrap_or_else(|line| panic!("unexpected stdout {line:?}"))
}

fn handshake_and_demo(spec: &str, encoding: Encoding) {
    let mut client = Client::connect(spec, encoding);
    client.hello();
    client.pinmap("scripted", &["LED", "TX"]);
    let events = client.advance(1_200_000).unwrap();
    assert_eq!(events.len(), 2, "{events:?}");
    client.bye();
}

#[test]
fn transports_tcp() {
    for (encoding, name) in [(Encoding::Json, "json"), (Encoding::Cbor, "cbor")] {
        let mut child = spawn(&[
            "serve",
            "--target",
            "scripted",
            "--listen",
            "tcp:127.0.0.1:0",
            "--encoding",
            name,
        ]);
        let spec = listening(&mut child);
        assert!(
            spec.starts_with("tcp:127.0.0.1:") && !spec.ends_with(":0"),
            "{spec}"
        );
        handshake_and_demo(&spec, encoding);
        assert_eq!(finish(child), (Some(0), String::new(), String::new()));
    }
    // IPv6 loopback and the defaults (tcp:127.0.0.1:0, CBOR).
    let mut child = spawn(&["serve", "--target", "scripted"]);
    let spec = listening(&mut child);
    assert!(spec.starts_with("tcp:127.0.0.1:"), "{spec}");
    handshake_and_demo(&spec, Encoding::Cbor);
    assert_eq!(finish(child).0, Some(0));
    if std::net::TcpListener::bind("[::1]:0").is_ok() {
        let mut child = spawn(&["serve", "--target", "scripted", "--listen", "tcp:[::1]:0"]);
        let spec = listening(&mut child);
        assert!(spec.starts_with("tcp:[::1]:"), "{spec}");
        handshake_and_demo(&spec, Encoding::Cbor);
        assert_eq!(finish(child).0, Some(0));
    }
}

#[cfg(unix)]
#[test]
fn transports_unix_socket() {
    let path = std::env::temp_dir().join(format!("mspice-emu-serve-{}.sock", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let listen = format!("unix:{}", path.display());
    let mut child = spawn(&[
        "serve",
        "--target",
        "scripted",
        "--listen",
        &listen,
        "--encoding",
        "json",
    ]);
    assert_eq!(listening(&mut child), listen);
    handshake_and_demo(&listen, Encoding::Json);
    assert_eq!(finish(child), (Some(0), String::new(), String::new()));
    assert!(!path.exists(), "socket file left behind");
}

#[cfg(windows)]
#[test]
fn transports_named_pipe() {
    // A blocked pipe write cannot time out: end the test process instead of
    // hanging.
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(30));
        eprintln!("transports_named_pipe: no result within 30 s");
        std::process::exit(101);
    });
    let listen = format!("pipe:mspice-emu-test-{}", std::process::id());
    let mut child = spawn(&[
        "serve",
        "--target",
        "scripted",
        "--listen",
        &listen,
        "--encoding",
        "json",
    ]);
    assert_eq!(listening(&mut child), listen);
    handshake_and_demo(&listen, Encoding::Json);
    assert_eq!(finish(child), (Some(0), String::new(), String::new()));
}

fn assert_fails(args: &[&str], code: i32, stderr: &str) {
    let output = Command::new(env!("CARGO_BIN_EXE_mspice-emu"))
        .args(args)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        stderr,
        "{args:?}"
    );
    assert_eq!(output.stdout, b"", "{args:?}");
    assert_eq!(output.status.code(), Some(code), "{args:?}");
}

#[test]
fn transports_rejected_addresses_and_arguments() {
    assert_fails(
        &[
            "serve",
            "--target",
            "scripted",
            "--listen",
            "tcp:0.0.0.0:5000",
        ],
        2,
        "error EMU006: listen address '0.0.0.0:5000' is not a loopback address\n",
    );
    assert_fails(
        &[
            "serve",
            "--target",
            "scripted",
            "--listen",
            "tcp:192.168.1.2:5000",
        ],
        2,
        "error EMU006: listen address '192.168.1.2:5000' is not a loopback address\n",
    );
    assert_fails(
        &[
            "serve",
            "--target",
            "scripted",
            "--listen",
            "tcp:localhost:5000",
        ],
        2,
        "error EMU006: invalid listen address 'tcp:localhost:5000'; expected tcp:<ip>:<port>, unix:<path> or pipe:<name>\n",
    );
    #[cfg(not(windows))]
    assert_fails(
        &["serve", "--target", "scripted", "--listen", "pipe:x"],
        2,
        "error EMU006: named pipes are supported on Windows only\n",
    );
    #[cfg(windows)]
    assert_fails(
        &["serve", "--target", "scripted", "--listen", "unix:x.sock"],
        2,
        "error EMU006: unix sockets are not supported on Windows\n",
    );
    let help = "; see 'mspice-emu --help'\n";
    let cases: [(&[&str], &str); 6] = [
        (&["serve"], "missing option '--target'"),
        (&["serve", "--target"], "missing value for '--target'"),
        (
            &["serve", "--target", "scripted", "--target", "scripted"],
            "unexpected argument '--target'",
        ),
        (
            &["serve", "--target", "scripted", "--port", "1"],
            "unexpected argument '--port'",
        ),
        (
            &["serve", "--target", "scripted", "--encoding", "xml"],
            "invalid encoding 'xml'; expected cbor or json",
        ),
        (
            &["serve", "--target", "scripted", "--listen"],
            "missing value for '--listen'",
        ),
    ];
    for (args, reason) in cases {
        assert_fails(args, 2, &format!("error EMU006: {reason}{help}"));
    }
    assert_fails(
        &["serve", "--target", "nope"],
        1,
        "error EMU001: unknown target 'nope'\n",
    );
    // TC-006-1: esp32s3 is no longer planned (emu#006 R1); stm32f4 is.
    // TC-007-1: stm32f4 is no longer planned (emu#007 R1); rtl_verilator is.
    // TC-008-2: rtl_verilator is planned on Windows and macOS (emu#008 R8);
    // on Linux `serve` asks for its design (no planned target left).
    if !cfg!(target_os = "linux") {
        assert_fails(
            &["serve", "--target", "rtl_verilator"],
            1,
            "error EMU002: target 'rtl_verilator' is planned and cannot be started yet\n",
        );
    } else {
        assert_fails(
            &["serve", "--target", "rtl_verilator"],
            2,
            "error EMU006: target 'rtl_verilator' needs '--design <file>'\n",
        );
    }
}

#[test]
fn transports_port_in_use() {
    let busy = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = format!("tcp:{}", busy.local_addr().unwrap());
    let output = Command::new(env!("CARGO_BIN_EXE_mspice-emu"))
        .args(["serve", "--target", "scripted", "--listen", &addr])
        .output()
        .unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    let prefix = format!("error EMU006: cannot listen on '{addr}': ");
    assert!(
        stderr.starts_with(&prefix) && stderr.len() > prefix.len() + 1,
        "{stderr}"
    );
    assert_eq!(output.stdout, b"");
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn protocol_errors_and_lost_connection_exit_1() {
    // Protocol error found by the endpoint.
    let mut child = spawn(&["serve", "--target", "scripted", "--encoding", "json"]);
    let spec = listening(&mut child);
    let mut client = Client::connect(&spec, Encoding::Json);
    client.hello();
    client.send(&Message::Advance { until: 5 });
    client.expect_error(STEP);
    drop(client);
    assert_eq!(
        finish(child),
        (
            Some(1),
            String::new(),
            "error P0008: unexpected message 'advance' in state 'ready'\n".to_string()
        )
    );
    // Client drops the connection during advance.
    let mut child = spawn(&["serve", "--target", "scripted", "--encoding", "json"]);
    let spec = listening(&mut child);
    let mut client = Client::connect(&spec, Encoding::Json);
    client.hello();
    client.pinmap("scripted", &["LED"]);
    client.send(&Message::Advance { until: 3_000_000 });
    drop(client);
    assert_eq!(
        finish(child),
        (
            Some(1),
            String::new(),
            "error EMU027: connection closed by the client without 'bye'\n".to_string()
        )
    );
}
