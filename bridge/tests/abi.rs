// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! Hook ABI (emu#006 R4): the bridge core of the QEMU patches
//! (`qemu/hooks/mspice_emu_core.c`) with a plain C test host
//! (`tests/abi/host.c`) instead of QEMU, built here with the system C
//! compiler `cc`. A device model with another ABI number than
//! `MSPICE_EMU_ABI` (1) is refused with `EMU016`.

// clippy.toml covers only test functions, not their helpers.
#![allow(clippy::unwrap_used, clippy::panic)]
// The QEMU side builds only on Linux (scripts/build-qemu.sh); a C compiler
// named `cc` exists on Linux and macOS.
#![cfg(unix)]

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// Builds the test host with a device model of ABI number `abi`.
fn host(abi: i32) -> PathBuf {
    host_with(abi, "plain", &[])
}

/// Like [`host`], with extra `-D` defines; `name` keeps the builds apart.
fn host_with(abi: i32, name: &str, defines: &[&str]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "mspice-emu-abi-{}-{abi}-{name}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join(format!("host-{abi}"));
    let repo = repo();
    let status = Command::new("cc")
        .args(["-std=c11", "-Wall", "-Wextra", "-Werror", "-O1"])
        .arg(format!("-DFIXTURE_ABI={abi}"))
        .args(defines.iter().map(|define| format!("-D{define}")))
        .arg("-I")
        .arg(repo.join("bridge/include"))
        .arg("-I")
        .arg(repo.join("qemu/hooks"))
        .arg(repo.join("qemu/hooks/mspice_emu_core.c"))
        .arg(repo.join("bridge/tests/abi/host.c"))
        .arg("-o")
        .arg(&out)
        .status()
        .unwrap();
    assert!(status.success(), "cc failed for ABI {abi}");
    out
}

/// Runs the host with `input` lines; returns its stdout lines and exit code.
fn run(host: &Path, input: &str) -> (Vec<String>, Option<i32>) {
    let mut child = Command::new(host)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    // A host that rejects the model exits at once, maybe before it reads
    // stdin: a broken pipe here is not a failure, the output decides.
    match child.stdin.take().unwrap().write_all(input.as_bytes()) {
        Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => {}
        other => other.unwrap(),
    }
    let lines = BufReader::new(child.stdout.take().unwrap())
        .lines()
        .map(Result::unwrap)
        .collect();
    let code = child.wait().unwrap().code();
    std::fs::remove_dir_all(host.parent().unwrap()).unwrap();
    (lines, code)
}

#[test]
fn model_of_the_bridge_abi_reports_edges() {
    let (lines, code) = run(&host(1), "run 2500\nrun 2500\nrun 2500\nquit\n");
    assert_eq!(
        lines,
        [
            "ready",
            "edge 1000 2 1",
            "stopped 1000 event",
            "edge 2000 2 0",
            "stopped 2000 event",
            "stopped 2500 horizon",
        ]
    );
    assert_eq!(code, Some(0));
}

#[test]
fn model_of_another_abi_is_emu016() {
    for abi in [0, 2] {
        let (lines, code) = run(&host(abi), "run 2500\nquit\n");
        assert_eq!(
            lines,
            [format!(
                "error EMU016 ABI version mismatch: device model {abi}, bridge 1"
            )],
            "ABI {abi}"
        );
        assert_eq!(code, Some(1), "ABI {abi}");
    }
}

/// emu#023: `input` lines reach the model's input handler at their time,
/// after the start at time 0; `discard` drops the later ones.
#[test]
fn inputs_reach_the_model_at_their_time() {
    let host = host_with(1, "input", &["FIXTURE_INPUT"]);
    let (lines, code) = run(
        &host,
        "input 0 EN 0\ninput 1500 EN 1\ninput 700 46 1\ninput 1500 0 0\n\
         input 2200 3 1\ndiscard 2000\nrun 2500\nrun 2500\nrun 2500\nquit\n",
    );
    assert_eq!(
        lines,
        [
            "ready",
            "in 0 EN 0",
            "in 0 START 1",
            "in 700 46 1",
            "edge 1000 2 1",
            "stopped 1000 event",
            "in 1500 EN 1",
            "in 1500 0 0",
            "edge 2000 2 0",
            "stopped 2000 event",
            "stopped 2500 horizon",
        ]
    );
    assert_eq!(code, Some(0));
}

#[test]
fn bad_input_line_is_emu015() {
    for line in [
        "input 10 X 1",
        "input 10 3 2",
        "input 10 1024 1",
        "input 10 EN",
    ] {
        let host = host_with(1, "bad", &["FIXTURE_INPUT"]);
        let (lines, code) = run(&host, &format!("{line}\nrun 2500\n"));
        assert_eq!(
            lines,
            [
                "ready".to_string(),
                format!("error EMU015 unknown command '{line}'")
            ],
            "{line}"
        );
        assert_eq!(code, Some(1), "{line}");
    }
}

#[test]
fn inputs_without_a_handler_start_nothing() {
    // A model without input handler (all models before emu#023): inputs
    // are accepted and dropped, no START.
    let host = host_with(1, "nohandler", &[]);
    let (lines, code) = run(&host, "input 500 EN 0\nrun 1500\nquit\n");
    assert_eq!(lines, ["ready", "edge 1000 2 1", "stopped 1000 event"]);
    assert_eq!(code, Some(0));
}

#[test]
fn wifi_messages_reach_the_model_at_their_time_and_go_back() {
    // emu#025: `wifi <ps> <hex>` both ways; pending like other inputs,
    // after pins at the same time; `discard` drops later ones.
    let host = host_with(1, "wifi", &["FIXTURE_WIFI", "FIXTURE_INPUT"]);
    let long = "ab".repeat(1600);
    let (lines, code) = run(
        &host,
        &format!(
            "wifi 1500 01ff\ninput 1500 EN 1\nwifi 700 {long}\nwifi 2300 0700\n\
             discard 2000\nrun 2500\nrun 2500\nrun 2500\nrun 2500\nrun 2500\nquit\n"
        ),
    );
    let back = format!("wifi 700 ac{}", "ab".repeat(1599));
    assert_eq!(
        lines,
        [
            "ready",
            "in 0 START 1",
            "wrx 700 1600 171",
            &back,
            "stopped 700 event",
            "edge 1000 2 1",
            "stopped 1000 event",
            "in 1500 EN 1",
            "wrx 1500 2 1",
            "wifi 1500 02ff",
            "stopped 1500 event",
            "edge 2000 2 0",
            "stopped 2000 event",
            "stopped 2500 horizon",
        ]
    );
    assert_eq!(code, Some(0));
}

#[test]
fn bad_wifi_line_is_emu015() {
    // Negative: odd hex, not hex, empty, too long (1601 bytes).
    let long = "00".repeat(1601);
    for message in ["123", "zz", "", long.as_str()] {
        let host = host_with(1, "badwifi", &["FIXTURE_WIFI"]);
        let line = format!("wifi 10 {message}");
        let (lines, code) = run(&host, &format!("{line}\nrun 2500\n"));
        let shown: String = line.chars().take(60).collect();
        assert_eq!(
            lines,
            [
                "ready".to_string(),
                format!("error EMU015 unknown command '{shown}'")
            ],
            "{message}"
        );
        assert_eq!(code, Some(1), "{message}");
    }
}

/// emu#040: a routed UART names its TX pins after the byte, from the next
/// byte on; RX bytes by pin reach the UART that listens there at their
/// time, else `EMU013` once per pin. A UART without route keeps its number;
/// a UART routed to no pin (`D` at 3000 ps) gives no line.
#[test]
fn routed_uart_follows_its_pins() {
    let host = host_with(1, "uart", &["FIXTURE_UART"]);
    let (lines, code) = run(
        &host,
        "rx 1500 46 120\nrx 1600 5 1\nrx 1700 5 2\nrx 2500 46 121\nrx 2600 46 122\n\
         run 4000\nrun 4000\nrun 4000\nrun 4000\nquit\n",
    );
    assert_eq!(
        lines,
        [
            "ready",
            "uart 1000 1 10 8N1 65 3,46",
            "stopped 1000 event",
            "uart 1000 0 10 8N1 66",
            "stopped 1000 event",
            "rx 1500 1 120",
            "log EMU013 UART RX bytes on GPIO5 dropped, no UART listens on this pin",
            "uart 2000 1 10 8N1 67 4",
            "stopped 2000 event",
            "log EMU013 UART RX bytes on GPIO46 dropped, no UART listens on this pin",
            "stopped 4000 horizon",
        ]
    );
    assert_eq!(code, Some(0));
}

#[test]
fn bad_rx_line_is_emu015() {
    for line in ["rx 10 1024 1", "rx 10 3 256", "rx 10 3"] {
        let host = host_with(1, "badrx", &["FIXTURE_UART"]);
        let (lines, code) = run(&host, &format!("{line}\nrun 2500\n"));
        assert_eq!(
            lines,
            [
                "ready".to_string(),
                format!("error EMU015 unknown command '{line}'")
            ],
            "{line}"
        );
        assert_eq!(code, Some(1), "{line}");
    }
}
