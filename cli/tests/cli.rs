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
    // TC-005-1: atmega328p was `planned`; emu#005 R1 makes it startable.
    // Working folder of the test is `cli/`: no downloads there, so
    // atmega328p is `not built` (built case: tests/avr.rs).
    // TC-006-1: esp32s3 was `planned`; emu#006 R1 makes it startable, so
    // without the QEMU build it is `not built` (built case: tests/esp32.rs).
    // TC-007-1: stm32f4 and stm32g0 were `planned`; emu#007 R1 makes them
    // startable, without Renode `not built` (built case: tests/stm32.rs).
    // rtl_verilator (emu#008) is the one planned target; its longer id and
    // emulator widen the id and emulator columns.
    // TC-008-2: rtl_verilator was `planned` everywhere; emu#008 R1 makes it
    // startable on Linux only (R8), without Verilator `not built` (built
    // case: tests/rtl.rs); Windows and macOS: `planned`.
    // TC-021-1: new row esp32 (emu#021 R1), next to esp32s3, `not built`
    // without the QEMU build (built case: tests/esp32/classic.rs).
    let rtl = if !cfg!(target_os = "linux") {
        "planned"
    } else {
        "not built"
    };
    assert_ok(
        &["list-targets"],
        &format!(
            "id             name                      emulator   status\n\
             scripted       Scripted microcontroller  built-in   available\n\
             esp32          ESP32                     QEMU       not built\n\
             esp32s3        ESP32-S3                  QEMU       not built\n\
             atmega328p     ATmega328P                simavr     not built\n\
             stm32f4        STM32F4                   Renode     not built\n\
             stm32g0        STM32G0                   Renode     not built\n\
             rtl_verilator  RTL design                Verilator  {rtl}\n"
        ),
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
// TC-005-1: `serve` help gained `--firmware` (emu#005 R6).
fn help_shows_every_command() {
    // TC-006-2: the firmware line named only atmega328p; emu#006 R1 needs
    // `--firmware <flash image>` for esp32s3 too.
    // TC-007-2: and `--firmware <ELF>` for stm32f4 and stm32g0 (emu#007 R6).
    // TC-008-3: and the rtl_verilator options `--design`, `--pins`,
    // `--clock-hz` (emu#008 R1).
    // TC-021-2: the flash image line also names esp32 (emu#021 R1).
    // TC-023-1: and `--serial` for esp32s3 plus the command `upload`
    // (emu#023 R2, R3).
    // TC-022-1: and `--module`, `--mem-report` for esp32, esp32s3 plus the
    // commands `modules` and `mem` (emu#022 R1, R3, R4).
    // TC-025-2: and `--radio`, `--radio-node` for esp32 and esp32s3
    // (emu#025 R2).
    let help = "Usage: mspice-emu <command>\n\
                \n\
                Commands:\n\
                \x20 list-targets           Show all targets and their status\n\
                \x20 demo [--target <id>]   Run a demo and print its pin events (default: scripted)\n\
                \x20 serve --target <id> [--firmware <file>] [--listen <address>] [--encoding cbor|json]\n\
                \x20                        Serve one engine over the draft protocol (MSpice docs/protocol/DRAFT.md)\n\
                \x20                        firmware: Intel HEX or ELF (atmega328p), flash image (esp32, esp32s3), ELF (stm32f4, stm32g0)\n\
                \x20                        rtl_verilator: --design <file.v> --pins <file> --clock-hz <n> instead of --firmware\n\
                \x20                        address: tcp:127.0.0.1:<port> (default tcp:127.0.0.1:0),\n\
                \x20                        tcp:[::1]:<port>, unix:<path> (not Windows), pipe:<name> (Windows)\n\
                \x20                        esp32s3: --serial tcp:127.0.0.1:<port> adds the USB-UART bridge of the\n\
                \x20                        board: pins DTR, RTS (out) for the auto-reset circuit, UART0, upload port\n\
                \x20                        esp32, esp32s3: --module <name> runs with the flash and PSRAM of the module;\n\
                \x20                        --module or --mem-report <file.json> print the memory report of the firmware\n\
                \x20                        (mspice_mem component) at the end, --mem-report also writes it as JSON\n\
                \x20                        esp32, esp32s3: --radio <cosim.toml> [--radio-node <id>] adds Wi-Fi on the\n\
                \x20                        simulated radio medium ([radio], [[radio.node]], [[radio.ap]])\n\
                \x20 modules [--json]       Show the ESP32 and ESP32-S3 module variants and their memory\n\
                \x20 mem <elf> --module <name> [--map <file>] [--partitions <file>] [--json]\n\
                \x20                        Memory use of an ESP-IDF app per region and in its app partition;\n\
                \x20                        default files next to the ELF: <name>.map, partition_table/partition-table.bin\n\
                \x20 upload <image> --port <address> [--baud <n>]\n\
                \x20                        Write a flash image (offset 0) through the ROM bootloader of a served\n\
                \x20                        esp32s3 (its --serial address); default baud 115200\n\
                \n\
                Options:\n\
                \x20 --help                 Show this help\n\
                \x20 --version [--json]     Show the version; --json: name, version and protocol range as JSON\n";
    assert_ok(&["--help"], help);
}

#[test]
fn rejects_unknown_and_planned_targets() {
    assert_error(
        &["demo", "--target", "nope"],
        1,
        "error EMU001: unknown target 'nope'\n",
    );
    // TC-005-1: atmega328p is no longer planned (emu#005 R1).
    // TC-006-1: esp32s3 is no longer planned (emu#006 R1).
    // TC-007-1: stm32f4 and stm32g0 are no longer planned (emu#007 R1).
    // TC-008-2: rtl_verilator is planned on Windows and macOS (emu#008 R8);
    // on Linux it starts and asks for its design.
    if !cfg!(target_os = "linux") {
        assert_error(
            &["demo", "--target", "rtl_verilator"],
            1,
            "error EMU002: target 'rtl_verilator' is planned and cannot be started yet\n",
        );
    } else {
        assert_error(
            &["demo", "--target", "rtl_verilator"],
            2,
            "error EMU006: target 'rtl_verilator' needs '--design <file>'\n",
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

fn version_json_line() -> String {
    format!(
        "{{\"name\":\"mspice-emu\",\"version\":\"{}\",\"protocol\":{{\"min\":0,\"max\":0}}}}\n",
        env!("CARGO_PKG_VERSION")
    )
}

#[test]
fn version_json_prints_one_line() {
    let line = version_json_line();
    assert_ok(&["--version", "--json"], &line);
    // Deterministic.
    assert_ok(&["--version", "--json"], &line);
    assert_ok(
        &["--version"],
        &format!("mspice-emu {}\n", env!("CARGO_PKG_VERSION")),
    );
}

#[test]
fn version_json_keys_in_contract_order() {
    let output = run(&["--version", "--json"]);
    let json = String::from_utf8(output.stdout).unwrap();
    let mut position = 0;
    for key in ["name", "version", "protocol", "min", "max"] {
        match json[position..].find(&format!("\"{key}\":")) {
            Some(found) => position += found + key.len() + 3,
            None => panic!("key '{key}' missing or out of order in {json}"),
        }
    }
    assert!(
        json.ends_with("}}\n") && json.lines().count() == 1,
        "{json}"
    );
}

#[test]
fn version_json_matches_cli_readme_example() {
    let readme = include_str!("../README.md");
    let example = readme
        .split("```json\n")
        .nth(1)
        .and_then(|rest| rest.split("```").next())
        .unwrap();
    let expected = version_json_line();
    assert_eq!(
        example, expected,
        "cli/README.md example differs from `mspice-emu --version --json`"
    );
}

#[test]
fn version_json_rejects_wrong_arguments() {
    let cases: [(&[&str], &str); 4] = [
        (&["--version", "--yaml"], "unexpected argument '--yaml'"),
        (&["--json"], "unknown command '--json'"),
        (&["--json", "--version"], "unknown command '--json'"),
        (&["--version", "--json", "x"], "unexpected argument 'x'"),
    ];
    for (args, reason) in cases {
        assert_error(
            args,
            2,
            &format!("error EMU006: {reason}; see 'mspice-emu --help'\n"),
        );
    }
}

#[test]
fn version_json_rejects_closed_stdout() {
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let output = Command::new(env!("CARGO_BIN_EXE_mspice-emu"))
        .args(["--version", "--json"])
        .stdin(Stdio::null())
        .stdout(writer)
        .stderr(Stdio::piped())
        .output()
        .unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(
        stderr.starts_with("error EMU007: cannot write output: ") && stderr.ends_with('\n'),
        "{stderr}"
    );
    assert_eq!(stderr.lines().count(), 1, "{stderr}");
    assert!(!stderr.contains("panicked"), "{stderr}");
    assert_eq!(output.status.code(), Some(1));
}

#[test]
fn radio_options_are_for_esp32_targets_only() {
    // emu#025: `--radio` and `--radio-node` add Wi-Fi to esp32 and esp32s3.
    for args in [
        &["serve", "--target", "atmega328p", "--radio", "cosim.toml"][..],
        &["serve", "--target", "scripted", "--radio-node", "esp"][..],
    ] {
        let target = args[2];
        assert_error(
            args,
            2,
            &format!(
                "error EMU006: '--radio' is for targets esp32 and esp32s3, not '{target}'; \
                 see 'mspice-emu --help'\n"
            ),
        );
    }
}
