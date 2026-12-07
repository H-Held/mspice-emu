// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! `mspice-emu serve` as a process: transports, exit codes, error texts.

// clippy.toml covers only test functions, not their helpers.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "../../bridge/tests/client/mod.rs"]
mod client;

use std::io::{BufRead, BufReader, Read};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use client::{Client, STEP};
use mspice_emu_bridge::protocol::{Encoding, Message};

fn spawn(args: &[&str]) -> Child {
    Command::new(env!("CARGO_BIN_EXE_mspice-emu"))
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

/// Reads the `listening on <address>` line; returns the address.
fn listening(child: &mut Child) -> String {
    let mut line = String::new();
    BufReader::new(child.stdout.as_mut().unwrap())
        .read_line(&mut line)
        .unwrap();
    line.strip_prefix("listening on ")
        .unwrap_or_else(|| panic!("unexpected stdout {line:?}"))
        .trim_end()
        .to_string()
}

/// Waits at most 10 s for the exit; returns exit code, rest of stdout,
/// stderr.
fn finish(mut child: Child) -> (Option<i32>, String, String) {
    let end = Instant::now() + STEP;
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if Instant::now() > end {
            child.kill().unwrap();
            panic!("serve did not exit within 10 s");
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    let mut stdout = String::new();
    let mut stderr = String::new();
    child
        .stdout
        .take()
        .unwrap()
        .read_to_string(&mut stdout)
        .unwrap();
    child
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut stderr)
        .unwrap();
    (status.code(), stdout, stderr)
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
    assert_fails(
        &["serve", "--target", "esp32s3"],
        1,
        "error EMU002: target 'esp32s3' is planned and cannot be started yet\n",
    );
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
