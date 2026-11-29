// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

// clippy.toml covers only test functions, not their helpers.
#![allow(clippy::unwrap_used, clippy::panic)]

use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

/// Runs the real binary. Kills it and fails after 10 s.
fn run(args: &[&str]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_mspice-emu"))
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let start = Instant::now();
    while child.try_wait().unwrap().is_none() {
        if start.elapsed() > Duration::from_secs(10) {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("timeout: {args:?}");
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    child.wait_with_output().unwrap()
}

fn assert_ok(args: &[&str], stdout: &str) {
    let output = run(args);
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "", "{args:?}");
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        stdout,
        "{args:?}"
    );
    assert_eq!(output.status.code(), Some(0), "{args:?}");
}

fn assert_error(args: &[&str], exit_code: i32, stderr: &str) {
    let output = run(args);
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        stderr,
        "{args:?}"
    );
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "", "{args:?}");
    assert_eq!(output.status.code(), Some(exit_code), "{args:?}");
}

#[test]
fn list_targets_shows_status_of_every_target() {
    assert_ok(
        &["list-targets"],
        "id          name                      emulator  status\n\
         scripted    Scripted microcontroller  built-in  available\n\
         esp32s3     ESP32-S3                  QEMU      planned\n\
         atmega328p  ATmega328P                simavr    planned\n\
         stm32f4     STM32F4                   Renode    planned\n\
         stm32g0     STM32G0                   Renode    planned\n",
    );
}

#[test]
fn demo_prints_events_in_order_and_end_time() {
    let expected = "1000000 ps  LED  high\n\
                    1500000 ps  TX   high\n\
                    2000000 ps  LED  low\n\
                    2000000 ps  TX   low\n\
                    3000000 ps  end\n";
    assert_ok(&["demo"], expected);
    assert_ok(&["demo", "--target", "scripted"], expected);
}

#[test]
fn help_shows_every_command() {
    let help = "Usage: mspice-emu <command>\n\
                \n\
                Commands:\n\
                \x20 list-targets           Show all targets and their status\n\
                \x20 demo [--target <id>]   Run a demo and print its pin events (default: scripted)\n\
                \n\
                Options:\n\
                \x20 --help                 Show this help\n\
                \x20 --version              Show the version\n";
    assert_ok(&["--help"], help);
}

#[test]
fn rejects_unknown_and_planned_targets() {
    assert_error(
        &["demo", "--target", "nope"],
        1,
        "error EMU001: unknown target 'nope'\n",
    );
    for id in ["esp32s3", "atmega328p", "stm32f4", "stm32g0"] {
        assert_error(
            &["demo", "--target", id],
            1,
            &format!("error EMU002: target '{id}' is planned and cannot be started yet\n"),
        );
    }
}

#[test]
fn rejects_wrong_arguments() {
    let cases: [(&[&str], &str); 6] = [
        (&[], "missing command"),
        (&["fly"], "unknown command 'fly'"),
        (&["list-targets", "now"], "unexpected argument 'now'"),
        (&["demo", "--speed"], "unexpected argument '--speed'"),
        (&["demo", "--target"], "missing value for '--target'"),
        (
            &["demo", "--target", "scripted", "x"],
            "unexpected argument 'x'",
        ),
    ];
    for (args, reason) in cases {
        assert_error(
            args,
            2,
            &format!("error EMU006: {reason}; see 'mspice-emu --help'\n"),
        );
    }
}
