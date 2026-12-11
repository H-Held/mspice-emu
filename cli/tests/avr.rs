// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! Target `atmega328p` (emu#005) through `mspice-emu serve`: simavr bridge,
//! example firmware, protocol. Needs `sh scripts/fetch-avr.sh` and
//! `sh scripts/build-examples-avr.sh`; without them the tests fail with the
//! `EMU008` text (R9), they are not skipped.

// clippy.toml covers only test functions, not their helpers.
#![allow(clippy::unwrap_used, clippy::panic)]

#[path = "../../bridge/tests/client/mod.rs"]
mod client;

use std::path::{Path, PathBuf};
#[cfg(target_os = "linux")]
use std::process::Child;
use std::process::Command;

mod common;

#[cfg(target_os = "linux")]
use client::{Client, Got, STEP};
use common::{finish, spawn_in};
#[cfg(target_os = "linux")]
use mspice_emu_bridge::protocol::{Encoding, Message, StopReason, Uart};

#[cfg(target_os = "linux")]
/// One CPU cycle at 16 MHz.
const CYCLE: u64 = 62_500;
#[cfg(target_os = "linux")]
const MS: u64 = 1_000_000_000;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

#[cfg(target_os = "linux")]
fn firmware(name: &str) -> String {
    format!("downloads/examples/avr/{name}")
}

#[cfg(target_os = "linux")]
/// Runs `serve` for `firmware`; returns the process and a connected client
/// after the handshake (capabilities `sample` and `uart`).
fn serve(firmware: &str) -> (Child, Client) {
    let mut child = spawn_in(
        &root(),
        &[
            "serve",
            "--target",
            "atmega328p",
            "--firmware",
            firmware,
            "--encoding",
            "json",
        ],
    );
    let Ok(spec) = common::read_listening(&mut child) else {
        let (code, _, stderr) = finish(child);
        panic!("serve did not start (exit {code:?}): {stderr}");
    };
    let mut client = Client::connect(&spec, Encoding::Json);
    let hello = client.hello_with(&["sample", "uart"]);
    assert_eq!(hello.capabilities, ["sample", "uart"]);
    (child, client)
}

#[cfg(target_os = "linux")]
/// Ends the session with `bye`; returns the stderr of `serve`.
fn close(mut client: Client, child: Child) -> String {
    client.bye();
    let (code, _, stderr) = finish(child);
    assert_eq!(code, Some(0), "{stderr}");
    stderr
}

#[cfg(target_os = "linux")]
/// Output events (`edge`, `uart`, `sample`) of `advance` steps up to `end`.
fn run_to(client: &mut Client, end: u64, volts: &dyn Fn(&str) -> f64) -> Vec<Message> {
    let mut events = Vec::new();
    let mut t_acc = 0;
    while t_acc < end {
        let step = client.advance_answering(end, volts).unwrap();
        for message in step {
            match message {
                Message::Stopped { at, .. } => t_acc = at,
                other => events.push(other),
            }
        }
    }
    events
}

#[cfg(target_os = "linux")]
fn edges(events: &[Message]) -> Vec<(u64, String, u8)> {
    events
        .iter()
        .filter_map(|message| match message {
            Message::Edge { t, pin, level } => Some((*t, pin.clone(), *level)),
            _ => None,
        })
        .collect()
}

#[cfg(target_os = "linux")]
fn uart_bytes(events: &[Message]) -> Vec<(u64, u8)> {
    events
        .iter()
        .filter_map(|message| match message {
            Message::Uart(uart) => Some(uart.data.iter().map(|byte| (uart.t, *byte))),
            _ => None,
        })
        .flatten()
        .collect()
}

#[cfg(target_os = "linux")]
fn near(t: u64, expected: u64) -> bool {
    t.abs_diff(expected) <= CYCLE
}

#[cfg(target_os = "linux")]
/// Event list of `firmware` up to `end` (all pins `out` that the example
/// uses), for the determinism checks.
fn event_list(firmware: &str, pins: &[(&str, &str)], end: u64) -> Vec<Message> {
    let (child, mut client) = serve(firmware);
    client.pinmap_modes("atmega328p", pins);
    let events = run_to(&mut client, end, &|_| 0.0);
    close(client, child);
    events
}

// ---------------------------------------------------------------- fast

#[test]
fn missing_build_is_emu008() {
    // Empty folder: no downloads/simavr/mspice-emu-simavr (C2, C19).
    let dir = std::env::temp_dir().join(format!("mspice-emu-avr-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let child = spawn_in(
        &dir,
        &["serve", "--target", "atmega328p", "--firmware", "blink.hex"],
    );
    let (code, stdout, stderr) = finish(child);
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(code, Some(1));
    assert_eq!(stdout, "");
    assert_eq!(
        stderr,
        "error EMU008: target 'atmega328p' needs 'downloads/simavr/mspice-emu-simavr'; \
         run scripts/fetch-avr.sh\n"
    );
}

#[test]
fn missing_firmware_option_is_emu006() {
    let child = spawn_in(&root(), &["serve", "--target", "atmega328p"]);
    let (code, stdout, stderr) = finish(child);
    assert_eq!((code, stdout.as_str()), (Some(2), ""));
    assert_eq!(
        stderr,
        "error EMU006: target 'atmega328p' needs '--firmware <file>'\n"
    );
}

#[test]
fn list_targets_status_follows_the_build() {
    let dir = std::env::temp_dir().join(format!("mspice-emu-list-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let status = |dir: &Path| {
        let output = Command::new(env!("CARGO_BIN_EXE_mspice-emu"))
            .current_dir(dir)
            .arg("list-targets")
            .output()
            .unwrap();
        String::from_utf8(output.stdout)
            .unwrap()
            .lines()
            .find(|line| line.starts_with("atmega328p"))
            .unwrap()
            .to_string()
    };
    let before = status(&dir);
    std::fs::create_dir_all(dir.join("downloads/simavr")).unwrap();
    std::fs::write(dir.join("downloads/simavr/mspice-emu-simavr"), b"").unwrap();
    let after = status(&dir);
    std::fs::remove_dir_all(&dir).unwrap();
    // TC-007-1: wider id and emulator columns since rtl_verilator (emu#008)
    // is listed; the status words are unchanged.
    assert_eq!(
        before,
        "atmega328p     ATmega328P                simavr     not built"
    );
    assert_eq!(
        after,
        "atmega328p     ATmega328P                simavr     available"
    );
}

/// Copy of the program in `<dir>/pkg`, as in an unpacked package (emu#018).
fn package_copy(dir: &Path) -> PathBuf {
    let exe = Path::new(env!("CARGO_BIN_EXE_mspice-emu"));
    let pkg = dir.join("pkg");
    std::fs::create_dir_all(&pkg).unwrap();
    let copy = pkg.join(exe.file_name().unwrap());
    std::fs::copy(exe, &copy).unwrap();
    copy
}

#[test]
fn package_layout_is_found_from_any_directory() {
    // emu#018 R7: `<exe dir>/emulators/...` is found whatever the working
    // directory is; without it the target is `not built` as before.
    let dir = std::env::temp_dir().join(format!("mspice-emu-pkg-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let exe = package_copy(&dir);
    let work = dir.join("work");
    std::fs::create_dir_all(&work).unwrap();
    let status = || {
        let output = Command::new(&exe)
            .current_dir(&work)
            .arg("list-targets")
            .output()
            .unwrap();
        String::from_utf8(output.stdout)
            .unwrap()
            .lines()
            .find(|line| line.starts_with("atmega328p"))
            .unwrap()
            .to_string()
    };
    let before = status();
    let bridge = dir.join("pkg/emulators/simavr/mspice-emu-simavr");
    std::fs::create_dir_all(bridge.parent().unwrap()).unwrap();
    std::fs::write(&bridge, b"").unwrap();
    let after = status();
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(before.ends_with(" not built"), "{before}");
    assert!(after.ends_with(" available"), "{after}");
}

#[cfg(target_os = "linux")]
#[test]
fn list_targets_names_missing_rtl_programs() {
    // emu#018 R9: with Verilator in the package but no perl, make or g++ in
    // PATH, rtl_verilator is not available and the line names them; other
    // targets keep their status.
    let dir = std::env::temp_dir().join(format!("mspice-emu-rtltools-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let exe = package_copy(&dir);
    let verilator = dir.join("pkg/emulators/verilator/install/bin/verilator");
    std::fs::create_dir_all(verilator.parent().unwrap()).unwrap();
    std::fs::write(&verilator, b"").unwrap();
    let tools = dir.join("tools");
    std::fs::create_dir_all(&tools).unwrap();
    let line = |id: &str| {
        let output = Command::new(&exe)
            .current_dir(&dir)
            .env("PATH", &tools)
            .arg("list-targets")
            .output()
            .unwrap();
        String::from_utf8(output.stdout)
            .unwrap()
            .lines()
            .find(|line| line.starts_with(id))
            .unwrap()
            .to_string()
    };
    assert!(
        line("rtl_verilator").ends_with(" needs perl, make, g++"),
        "{}",
        line("rtl_verilator")
    );
    assert!(line("scripted").ends_with(" available"));
    for tool in ["perl", "make", "g++"] {
        std::fs::write(tools.join(tool), b"").unwrap();
    }
    assert!(
        line("rtl_verilator").ends_with(" available"),
        "{}",
        line("rtl_verilator")
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

// ---------------------------------------------------------------- simavr

// TC-005-2: tests that need simavr compile only on Linux (decision
// 2026-12-08-005 point 3). simavr builds only there; on Windows and macOS
// `missing_build_is_emu008` checks the EMU008 text. Assertions unchanged.

#[cfg(target_os = "linux")]
mod speed_medium {
    use super::*;

    /// Child processes of `pid` (Linux `/proc`).
    fn children(pid: u32) -> Vec<u32> {
        let tasks = std::fs::read_dir(format!("/proc/{pid}/task")).unwrap();
        tasks
            .map(|task| {
                let path = task.unwrap().path().join("children");
                std::fs::read_to_string(path).unwrap_or_default()
            })
            .flat_map(|text| {
                text.split_whitespace()
                    .map(|n| n.parse().unwrap())
                    .collect::<Vec<u32>>()
            })
            .collect()
    }

    #[test]
    fn serve_starts_and_stops_the_bridge_program() {
        // C1
        let output = Command::new(env!("CARGO_BIN_EXE_mspice-emu"))
            .current_dir(root())
            .arg("list-targets")
            .output()
            .unwrap();
        // TC-007-1: wider id and emulator columns since rtl_verilator (emu#008)
        // is listed; the status words are unchanged.
        assert!(
            String::from_utf8(output.stdout)
                .unwrap()
                .contains("atmega328p     ATmega328P                simavr     available\n")
        );
        let (child, mut client) = serve(&firmware("blink.hex"));
        let bridge = children(child.id());
        assert_eq!(bridge.len(), 1, "one mspice-emu-simavr child");
        let cmdline = std::fs::read_to_string(format!("/proc/{}/cmdline", bridge[0])).unwrap();
        assert!(cmdline.contains("mspice-emu-simavr"), "{cmdline}");
        client.pinmap_modes("atmega328p", &[("PB1", "out")]);
        close(client, child);
        assert!(
            !Path::new(&format!("/proc/{}", bridge[0])).exists(),
            "bridge process left over"
        );
    }

    #[test]
    fn blink_toggles_pb1_every_half_second() {
        // C3
        let (child, mut client) = serve(&firmware("blink.hex"));
        client.pinmap_modes("atmega328p", &[("PB1", "out")]);
        let events = edges(&run_to(&mut client, 2_100 * MS, &|_| 0.0));
        close(client, child);
        assert_eq!(events.len(), 4, "{events:?}");
        for (n, (t, pin, level)) in events.iter().enumerate() {
            let expected = (n as u64 + 1) * 500 * MS;
            assert!(
                near(*t, expected),
                "edge {n} at {t} ps, expected {expected}"
            );
            assert_eq!((pin.as_str(), *level), ("PB1", u8::from(n % 2 == 0)));
        }
    }

    #[test]
    fn blink_quiet_horizon_then_backward_advance_is_rejected() {
        // C4
        let (child, mut client) = serve(&firmware("blink.hex"));
        client.pinmap_modes("atmega328p", &[("PB1", "out")]);
        let step = client.advance(400 * MS).unwrap();
        assert_eq!(
            step,
            [Message::Stopped {
                at: 400 * MS,
                reason: StopReason::Horizon
            }]
        );
        client.send(&Message::Advance { until: 300 * MS });
        let (code, text) = client.expect_error(STEP);
        assert_eq!(code, "P0010");
        assert_eq!(
            text,
            "invalid value for 'until' in 'advance': must be greater than 400000000000"
        );
        let (code, _, _) = finish(child);
        assert_eq!(code, Some(1));
    }

    #[test]
    fn pwm_has_period_and_high_time_of_the_timer() {
        // C5: three periods after the first rising edge.
        let (child, mut client) = serve(&firmware("pwm.hex"));
        client.pinmap_modes("atmega328p", &[("PD6", "out")]);
        let events = edges(&run_to(&mut client, 4 * 1_024_000_000, &|_| 0.0));
        close(client, child);
        // Expected: frequency 976.5625 Hz, duty 65/256 = 25.390625 %.
        let frequency_hz = 976.5625;
        let duty = 65.0 / 256.0;
        let period = (1e12 / frequency_hz) as u64;
        let high = (period as f64 * duty) as u64;
        let rises: Vec<u64> = events.iter().filter(|e| e.2 == 1).map(|e| e.0).collect();
        let falls: Vec<u64> = events.iter().filter(|e| e.2 == 0).map(|e| e.0).collect();
        assert!(rises.len() >= 4 && falls.len() >= 3, "{events:?}");
        for pair in rises.windows(2) {
            assert!(
                near(pair[1] - pair[0], period),
                "frequency: period {} ps, expected {period} ps ({frequency_hz} Hz)",
                pair[1] - pair[0]
            );
        }
        for (rise, fall) in rises.iter().zip(&falls) {
            assert!(
                near(fall - rise, high),
                "duty: high time {} ps, expected {high} ps ({} %)",
                fall - rise,
                duty * 100.0
            );
        }
    }

    /// Text lines the `adc` example sends for the given voltages.
    fn adc_lines(voltages: &[f64]) -> Vec<String> {
        let (child, mut client) = serve(&firmware("adc.hex"));
        client.pinmap_modes("atmega328p", &[("PC0", "adc"), ("PD1", "out")]);
        let count = std::cell::Cell::new(0);
        let volts = |pin: &str| {
            assert_eq!(pin, "PC0");
            let n = count.get();
            count.set(n + 1);
            voltages[n.min(voltages.len() - 1)]
        };
        // One conversion every 10 ms plus the time to send the line.
        let events = run_to(&mut client, 16 * voltages.len() as u64 * MS, &volts);
        close(client, child);
        let samples = events
            .iter()
            .filter(|m| matches!(m, Message::Sample { .. }))
            .count();
        assert!(samples >= voltages.len(), "{events:?}");
        let text: Vec<u8> = uart_bytes(&events).iter().map(|(_, b)| *b).collect();
        String::from_utf8(text)
            .unwrap()
            .lines()
            .map(str::to_string)
            .collect()
    }

    #[test]
    fn adc_converts_engine_voltages() {
        // C7, C8 (first part)
        let lines = adc_lines(&[2.5, 0.0, 5.0, 5.5]);
        assert!(lines.len() >= 4, "{lines:?}");
        let mid: i32 = lines[0].parse().unwrap();
        assert!((511..=513).contains(&mid), "2.5 V gave {mid}");
        assert_eq!(&lines[1..4], ["0", "1023", "1023"]);
    }

    #[test]
    fn adc_channel_without_node_stops_with_emu012() {
        // C8 (second part): PC0 (ADC0) is not mapped as `adc`.
        let (child, mut client) = serve(&firmware("adc.hex"));
        client.pinmap_modes("atmega328p", &[("PC1", "adc"), ("PD1", "out")]);
        client.send(&Message::Advance { until: 100 * MS });
        let mut got = Vec::new();
        loop {
            match client.recv(STEP) {
                Got::Closed => break,
                Got::Timeout => panic!("hang after EMU012: {got:?}"),
                other => got.push(other),
            }
        }
        assert!(got.is_empty(), "{got:?}");
        let (code, stdout, stderr) = finish(child);
        assert_eq!(code, Some(1));
        assert!(stdout.is_empty());
        assert_eq!(stderr, "error EMU012: ADC channel 0 has no mapped node\n");
    }

    /// Runs `uart_echo` with engine bytes `(t, byte)` up to `end`. Inputs
    /// discarded by an early stop are sent again (DRAFT.md section 7).
    fn echo(inputs: &[(u64, u8)], end: u64) -> (Vec<(u64, u8)>, Vec<Message>, String) {
        let (child, mut client) = serve(&firmware("uart_echo.hex"));
        client.pinmap_modes("atmega328p", &[("PD0", "in"), ("PD1", "out")]);
        let mut t_acc = 0;
        let mut events = Vec::new();
        while t_acc < end {
            for (t, byte) in inputs.iter().filter(|(t, _)| *t >= t_acc && *t > 0) {
                client.send(&Message::Uart(Uart {
                    t: *t,
                    pin: "PD0".to_string(),
                    baud: 9600,
                    format: "8N1".to_string(),
                    data: vec![*byte],
                }));
            }
            let step = match client.advance(end) {
                Ok(step) => step,
                Err(error) => {
                    let (_, _, stderr) = finish(child);
                    panic!("{error}; stderr: {stderr}");
                }
            };
            for message in step {
                match message {
                    Message::Stopped { at, reason } => {
                        // Inputs at or before an early stop stay applied.
                        t_acc = if reason == StopReason::Event {
                            at + 1
                        } else {
                            at
                        };
                    }
                    other => events.push(other),
                }
            }
        }
        let stderr = close(client, child);
        (uart_bytes(&events), events, stderr)
    }

    #[test]
    fn uart_echo_returns_bytes_in_order() {
        // C9: A, B, C 1040000000 ps (10 bit times) apart, after RX is on.
        let start = 2 * MS;
        let inputs = [
            (start, b'A'),
            (start + 1_040_000_000, b'B'),
            (start + 2_080_000_000, b'C'),
        ];
        let (bytes, events, _) = echo(&inputs, 10 * MS);
        assert_eq!(
            bytes.iter().map(|(_, b)| *b).collect::<Vec<_>>(),
            b"ABC",
            "{events:?}"
        );
        // Received after the stop bit, then sent: start bit after the input
        // frame (10 bits of 104000000 ps).
        for ((t, _), (sent, _)) in bytes.iter().zip(&inputs) {
            assert!(*t > sent + 10 * 104_000_000, "echo at {t} ps, sent {sent}");
        }
        for message in &events {
            if let Message::Uart(uart) = message {
                // Bit time 1664 cycles = 104000000 ps; baud 1e12 / 104e6.
                assert_eq!((uart.baud, uart.format.as_str()), (9615, "8N1"));
            }
        }
    }

    #[test]
    fn uart_byte_before_receiver_on_is_dropped_with_emu013() {
        // C10: the receiver goes on 1 ms after reset.
        let (bytes, _, stderr) = echo(&[(500_000_000, b'A')], 5 * MS);
        assert!(bytes.is_empty(), "{bytes:?}");
        assert_eq!(
            stderr,
            "warning EMU013: UART RX byte 0x41 dropped, receiver disabled\n"
        );
    }

    #[test]
    fn unmapped_output_pin_is_logged_once_with_emu014() {
        let (child, mut client) = serve(&firmware("blink.hex"));
        client.pinmap_modes("atmega328p", &[("PB0", "out")]);
        let events = run_to(&mut client, 1_100 * MS, &|_| 0.0);
        let stderr = close(client, child);
        assert!(events.is_empty(), "{events:?}");
        assert_eq!(
            stderr,
            "warning EMU014: pin PB1 is not mapped, change ignored\n"
        );
    }

    #[test]
    fn hex_and_elf_give_the_same_events() {
        // C11
        let pins = [("PB1", "out")];
        assert_eq!(
            event_list(&firmware("blink.hex"), &pins, 1_100 * MS),
            event_list(&firmware("blink.elf"), &pins, 1_100 * MS)
        );
    }

    /// Builds `examples/avr/blink.c` for `mcu` to `out` with the fetched
    /// avr-gcc (fixtures of the firmware tests).
    fn build_blink(mcu: &str, out: &Path) -> std::io::Result<std::process::ExitStatus> {
        Command::new(root().join("downloads/avr/avr-gcc-15.2.0-x64-linux/bin/avr-gcc"))
            .arg(format!("-mmcu={mcu}"))
            .args(["-Os", "-o"])
            .arg(out)
            .arg(root().join("examples/avr/blink.c"))
            .status()
    }

    #[test]
    fn bad_firmware_is_emu011() {
        // C12
        let dir = std::env::temp_dir().join(format!("mspice-emu-fw-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let text = dir.join("notes.txt");
        std::fs::write(&text, "not firmware\n").unwrap();
        // Fixture for another chip, built now with the fetched avr-gcc.
        let other = dir.join("atmega8.elf");
        let built = build_blink("atmega8", &other);
        let cases = [
            (
                "nope.hex".to_string(),
                "error EMU011: firmware 'nope.hex' not found or not a valid AVR image\n"
                    .to_string(),
            ),
            (
                text.display().to_string(),
                format!(
                    "error EMU011: firmware '{}' not found or not a valid AVR image\n",
                    text.display()
                ),
            ),
            (
                other.display().to_string(),
                format!(
                    "error EMU011: firmware '{}' is not for atmega328p\n",
                    other.display()
                ),
            ),
        ];
        assert!(built.unwrap().success(), "atmega8 fixture does not build");
        for (path, expected) in cases {
            let child = spawn_in(
                &root(),
                &["serve", "--target", "atmega328p", "--firmware", &path],
            );
            let (code, stdout, stderr) = finish(child);
            assert_eq!((code, stdout.as_str()), (Some(1), ""), "{path}");
            assert_eq!(stderr, expected);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Byte range of the ELF32 section `name` in `elf` (little endian).
    fn elf32_section(elf: &[u8], name: &str) -> Option<std::ops::Range<usize>> {
        let u16_at = |o: usize| usize::from(u16::from_le_bytes([elf[o], elf[o + 1]]));
        let u32_at = |o: usize| u32::from_le_bytes(elf[o..o + 4].try_into().unwrap()) as usize;
        let (shoff, shentsize, shnum, shstrndx) =
            (u32_at(0x20), u16_at(0x2e), u16_at(0x30), u16_at(0x32));
        let header = |i: usize| shoff + i * shentsize;
        let names = u32_at(header(shstrndx) + 16);
        (0..shnum).find_map(|i| {
            let h = header(i);
            let start = names + u32_at(h);
            let end = start + elf[start..].iter().position(|&b| b == 0)?;
            (&elf[start..end] == name.as_bytes()).then(|| {
                let offset = u32_at(h + 16);
                offset..offset + u32_at(h + 20)
            })
        })
    }

    #[test]
    fn elf_device_name_without_nul_is_emu011() {
        // emu#014: device name in `.note.gnu.avr.deviceinfo` runs to the
        // section end without NUL: bad firmware, no read past the section.
        let dir = std::env::temp_dir().join(format!("mspice-emu-nonul-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let elf = dir.join("blink.elf");
        let built = build_blink("atmega328p", &elf);
        assert!(
            built.unwrap().success(),
            "atmega328p fixture does not build"
        );
        let mut bytes = std::fs::read(&elf).unwrap();
        let section = elf32_section(&bytes, ".note.gnu.avr.deviceinfo").expect("deviceinfo");
        let name = section.start
            + bytes[section.clone()]
                .windows(10)
                .position(|w| w == b"atmega328p")
                .expect("device name");
        bytes[name..section.end].fill(b'x');
        let bad = dir.join("no_nul.elf");
        std::fs::write(&bad, &bytes).unwrap();
        let path = bad.display().to_string();
        let child = spawn_in(
            &root(),
            &["serve", "--target", "atmega328p", "--firmware", &path],
        );
        let (code, stdout, stderr) = finish(child);
        assert_eq!((code, stdout.as_str()), (Some(1), ""));
        assert_eq!(
            stderr,
            format!("error EMU011: firmware '{path}' not found or not a valid AVR image\n")
        );
        // The unchanged ELF still runs: same events as the HEX file.
        assert_eq!(
            event_list(&elf.display().to_string(), &[("PB1", "out")], 1_100 * MS),
            event_list(&firmware("blink.hex"), &[("PB1", "out")], 1_100 * MS)
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn package_runs_blink_from_another_directory() {
        // emu#018 R7: the bridge next to the copied program, started from a
        // folder without `downloads/`, gives the same edges as the repository.
        let dir = std::env::temp_dir().join(format!("mspice-emu-pkgrun-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let exe = package_copy(&dir);
        let bridge = dir.join("pkg/emulators/simavr/mspice-emu-simavr");
        std::fs::create_dir_all(bridge.parent().unwrap()).unwrap();
        std::fs::copy(root().join("downloads/simavr/mspice-emu-simavr"), &bridge).unwrap();
        let work = dir.join("work");
        std::fs::create_dir_all(&work).unwrap();
        let blink = root().join(firmware("blink.hex"));
        let mut child = std::process::Command::new(&exe)
            .current_dir(&work)
            .args([
                "serve",
                "--target",
                "atmega328p",
                "--encoding",
                "json",
                "--firmware",
            ])
            .arg(&blink)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let Ok(spec) = common::read_listening(&mut child) else {
            let (code, _, stderr) = finish(child);
            panic!("package serve did not start (exit {code:?}): {stderr}");
        };
        let mut client = Client::connect(&spec, Encoding::Json);
        client.hello_with(&["sample", "uart"]);
        let pins = [("PB1", "out")];
        client.pinmap_modes("atmega328p", &pins);
        let events = run_to(&mut client, 1_100 * MS, &|_| 0.0);
        close(client, child);
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(!edges(&events).is_empty());
        assert_eq!(
            edges(&events),
            edges(&event_list(&firmware("blink.hex"), &pins, 1_100 * MS))
        );
    }

    #[test]
    fn two_runs_give_identical_event_lists() {
        // C13
        for (name, pins, end) in [
            ("blink.hex", &[("PB1", "out")][..], 1_100 * MS),
            ("pwm.hex", &[("PD6", "out")][..], 5 * MS),
            (
                "uart_echo.hex",
                &[("PD0", "in"), ("PD1", "out")][..],
                5 * MS,
            ),
        ] {
            let first = event_list(&firmware(name), pins, end);
            assert!(!first.is_empty() || name == "uart_echo.hex", "{name}");
            assert_eq!(first, event_list(&firmware(name), pins, end), "{name}");
        }
    }
}
