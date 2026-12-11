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
    // Test-Change TC-028-2: `power` offered too (emu#028 R1); not agreed here.
    assert_eq!(hello.capabilities, ["power", "sample", "uart"]);
    (child, client)
}

#[cfg(target_os = "linux")]
/// Like [`serve`], the engine agrees `power` too (emu#028).
fn serve_power(firmware: &str) -> (Child, Client) {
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
    let hello = client.hello_with(&["power", "uart"]);
    assert_eq!(hello.capabilities, ["power", "sample", "uart"]);
    (child, client)
}

#[cfg(target_os = "linux")]
/// Every message but `stopped` of `advance` steps until `t_acc` is `end`.
fn run_until(client: &mut Client, end: u64) -> Vec<Message> {
    let mut events = Vec::new();
    while client.accepted_time() < end {
        let step = client.advance(end).unwrap();
        events.extend(
            step.into_iter()
                .filter(|message| !matches!(message, Message::Stopped { .. })),
        );
    }
    events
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

    /// `edge` from the engine on `PD2`.
    fn pd2(t: u64, level: u8) -> Message {
        Message::Edge {
            t,
            pin: "PD2".to_string(),
            level,
        }
    }

    #[test]
    fn sleep_example_reports_power_down_idle_and_wake_on_int0() {
        // emu#028 C5: active -> power_down -> active on INT0 (PD2 low at
        // 1 ms, exactly then) -> idle -> active (Timer1) -> power_down.
        let (child, mut client) = serve_power(&firmware("sleep.hex"));
        client.pinmap_modes("atmega328p", &[("PB5", "out"), ("PD2", "in")]);
        client.send(&pd2(0, 1));
        let mut events = run_until(&mut client, MS);
        client.send(&pd2(MS, 0));
        events.extend(run_until(&mut client, MS + 20_000_000));
        client.send(&pd2(MS + 20_000_000, 1));
        events.extend(run_until(&mut client, 5 * MS));
        close(client, child);
        let trace = common::power_lines(&events);
        let expected = include_str!("traces/atmega328p_sleep.power");
        common::check_power_trace(&trace, expected).unwrap();
        // The LED marks the phases between the states.
        let leds = edges(&events);
        assert_eq!(leds.len(), 2, "{leds:?}");
        assert!(MS < leds[0].0 && leds[0].0 < 1_002_562_500, "{leds:?}");
        assert!(
            2_001_875_000 < leds[1].0 && leds[1].0 < 2_003_875_000,
            "{leds:?}"
        );
        // C7: the trace check sees one swapped state.
        let swapped = expected.replace("cpu idle", "cpu power_save");
        assert_eq!(
            common::check_power_trace(&trace, &swapped),
            Err(
                "power message 3: got '1002562500 cpu idle', expected '1002562500 cpu power_save'"
                    .to_string()
            )
        );
    }

    #[test]
    fn firmware_without_sleep_reports_only_the_reset_state() {
        // emu#028 C8: uart_echo never sleeps.
        let (child, mut client) = serve_power(&firmware("uart_echo.hex"));
        client.pinmap_modes("atmega328p", &[("PD1", "out")]);
        let events = run_until(&mut client, 20 * MS);
        close(client, child);
        assert_eq!(
            common::power_lines(&events),
            ["0 cpu active 16000000"],
            "{events:?}"
        );
    }

    #[test]
    fn engine_without_power_gets_no_power_message_from_sleeping_firmware() {
        // emu#028 C2: same sleeping firmware, `power` not agreed.
        let (child, mut client) = serve(&firmware("sleep.hex"));
        client.pinmap_modes("atmega328p", &[("PB5", "out"), ("PD2", "in")]);
        client.send(&pd2(0, 1));
        let mut events = run_until(&mut client, MS);
        client.send(&pd2(MS, 0));
        events.extend(run_until(&mut client, 5 * MS));
        close(client, child);
        assert!(common::power_lines(&events).is_empty(), "{events:?}");
        assert_eq!(edges(&events).len(), 2, "{events:?}");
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
        let inputs: Vec<_> = inputs.iter().map(|(t, b)| (*t, vec![*b])).collect();
        echo_frames("8N1", &inputs, end)
    }

    /// As [`echo`], one `uart` event of `format` per `(t, bytes)`.
    fn echo_frames(
        format: &str,
        inputs: &[(u64, Vec<u8>)],
        end: u64,
    ) -> (Vec<(u64, u8)>, Vec<Message>, String) {
        let (child, mut client) = serve(&firmware("uart_echo.hex"));
        client.pinmap_modes("atmega328p", &[("PD0", "in"), ("PD1", "out")]);
        let mut t_acc = 0;
        let mut events = Vec::new();
        while t_acc < end {
            for (t, bytes) in inputs.iter().filter(|(t, _)| *t >= t_acc && *t > 0) {
                client.send(&Message::Uart(Uart {
                    t: *t,
                    pin: "PD0".to_string(),
                    baud: 9600,
                    format: format.to_string(),
                    data: bytes.clone(),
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

    /// Builds `cli/tests/avr/uart_parity.c` with parity mode `upm` to an
    /// ELF file in `dir`; returns its path.
    fn build_uart_parity(upm: u8, dir: &Path) -> String {
        let out = dir.join(format!("uart_parity_{upm}.elf"));
        let status =
            Command::new(root().join("downloads/avr/avr-gcc-15.2.0-x64-linux/bin/avr-gcc"))
                .args(["-mmcu=atmega328p", "-Os", &format!("-DUPM={upm}"), "-o"])
                .arg(&out)
                .arg(root().join("cli/tests/avr/uart_parity.c"))
                .status()
                .unwrap();
        assert!(status.success(), "uart_parity UPM {upm} does not build");
        out.display().to_string()
    }

    /// Format and start distance in bit times of the two bytes that
    /// `uart_parity` sends back to back with parity mode `upm`.
    fn two_bytes(upm: u8) -> (String, u64) {
        let dir = std::env::temp_dir().join(format!("mspice-emu-031-{}-{upm}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let elf = build_uart_parity(upm, &dir);
        let events = event_list(&elf, &[("PD1", "out")], 5 * MS);
        std::fs::remove_dir_all(&dir).unwrap();
        let uarts: Vec<&Uart> = events
            .iter()
            .filter_map(|m| match m {
                Message::Uart(uart) => Some(uart),
                _ => None,
            })
            .collect();
        assert_eq!(uarts.len(), 2, "{events:?}");
        assert_eq!(uarts[0].data, b"A");
        assert_eq!(uarts[1].data, b"B");
        assert_eq!(uarts[0].format, uarts[1].format);
        // Bit time 1664 cycles = 104000000 ps.
        let distance = uarts[1].t - uarts[0].t;
        assert_eq!(distance % 104_000_000, 0, "{distance} ps");
        (uarts[0].format.clone(), distance / 104_000_000)
    }

    #[test]
    fn uart_reserved_parity_mode_is_no_parity() {
        // emu#031 C1/C2: UPM0 = 01 (reserved): format 8N1 and 10 bit times
        // per frame (before: 8N1 but 11 bit times).
        assert_eq!(two_bytes(1), ("8N1".to_string(), 10));
    }

    #[test]
    fn uart_parity_modes_keep_format_and_frame_length() {
        // emu#031 C3, R2: none, even, odd as before.
        assert_eq!(two_bytes(0), ("8N1".to_string(), 10));
        assert_eq!(two_bytes(2), ("8E1".to_string(), 11));
        assert_eq!(two_bytes(3), ("8O1".to_string(), 11));
    }

    #[test]
    fn uart_input_of_every_protocol_format_reaches_the_firmware() {
        // emu#041: each format gets its frame length, none is refused.
        // Byte spacing inside one event: unit test in bridge/src/simavr.rs.
        let start = 2 * MS;
        for format in ["8N1", "8N2", "8E1", "8O1"] {
            let inputs = [(start, vec![b'A']), (start + 2 * MS, vec![b'B'])];
            let (bytes, events, stderr) = echo_frames(format, &inputs, 10 * MS);
            assert_eq!(
                bytes.iter().map(|(_, b)| *b).collect::<Vec<_>>(),
                b"AB",
                "{format}: {events:?}"
            );
            assert!(stderr.is_empty(), "{format}: {stderr}");
        }
    }

    #[test]
    fn uart_input_with_malformed_format_is_rejected_with_p0010() {
        // emu#041: never a guessed frame length.
        for format in ["8X1", "10N1", "7N1", ""] {
            let (child, mut client) = serve(&firmware("uart_echo.hex"));
            client.pinmap_modes("atmega328p", &[("PD0", "in"), ("PD1", "out")]);
            client.send(&Message::Uart(Uart {
                t: 2 * MS,
                pin: "PD0".to_string(),
                baud: 9600,
                format: format.to_string(),
                data: vec![b'A'],
            }));
            let (code, text) = client.expect_error(STEP);
            assert_eq!(code, "P0010", "{format:?}");
            assert_eq!(
                text, "invalid value for 'format' in 'uart': must be '8N1', '8E1', '8O1' or '8N2'",
                "{format:?}"
            );
            let (code, _, _) = finish(child);
            assert_eq!(code, Some(1), "{format:?}");
        }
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

    // ------------------------------------------------ bridge program (emu#030)

    /// Line protocol output of `downloads/simavr/mspice-emu-simavr`.
    struct BridgeRun {
        /// `uart` lines: (cycle, byte).
        uart: Vec<(u64, u8)>,
        /// `edge` lines: (cycle, pin, level).
        edges: Vec<(u64, String, u8)>,
        /// Other lines (`log`, `error`).
        other: Vec<String>,
        code: Option<i32>,
        stderr: String,
    }

    /// Runs the bridge program for `firmware` (path from the repository
    /// root): sends `inputs` (protocol lines), then `run <end>` until the
    /// horizon. Stops early if the program ends.
    fn bridge_run(firmware: &str, inputs: &[String], end: u64) -> BridgeRun {
        use std::io::{BufRead, BufReader, Read, Write};
        use std::process::Stdio;
        let mut child = Command::new(root().join("downloads/simavr/mspice-emu-simavr"))
            .current_dir(root())
            .arg(firmware)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        let mut stdout = BufReader::new(child.stdout.take().unwrap());
        // Read stderr on the side: a full pipe would block the program.
        let mut err = child.stderr.take().unwrap();
        let stderr = std::thread::spawn(move || {
            // simavr writes lost bytes raw into its messages.
            let mut bytes = Vec::new();
            err.read_to_end(&mut bytes).unwrap();
            String::from_utf8_lossy(&bytes).into_owned()
        });
        let mut line = String::new();
        stdout.read_line(&mut line).unwrap();
        assert_eq!(line, "ready\n");
        let mut text = inputs.join("\n");
        text.push('\n');
        let mut run = BridgeRun {
            uart: Vec::new(),
            edges: Vec::new(),
            other: Vec::new(),
            code: None,
            stderr: String::new(),
        };
        let mut open = stdin.write_all(text.as_bytes()).is_ok();
        'steps: while open {
            open = writeln!(stdin, "run {end}").is_ok();
            loop {
                line.clear();
                if stdout.read_line(&mut line).unwrap() == 0 {
                    break 'steps;
                }
                let words: Vec<&str> = line.split_whitespace().collect();
                match words[..] {
                    ["stopped", _, "horizon"] => break 'steps,
                    ["stopped", _, "event"] => break,
                    ["uart", cycle, _, _, _, byte] => {
                        run.uart
                            .push((cycle.parse().unwrap(), byte.parse().unwrap()));
                    }
                    ["edge", cycle, pin, level] => run.edges.push((
                        cycle.parse().unwrap(),
                        pin.to_string(),
                        level.parse().unwrap(),
                    )),
                    _ => run.other.push(line.trim_end().to_string()),
                }
            }
        }
        if open {
            let _ = writeln!(stdin, "quit");
        }
        drop(stdin);
        let mut rest = String::new();
        stdout.read_to_string(&mut rest).unwrap();
        run.other.extend(rest.lines().map(str::to_string));
        run.code = child.wait().unwrap().code();
        run.stderr = stderr.join().unwrap();
        run
    }

    /// Engine cycles of `count` UART bytes back to back from 2 ms (receiver
    /// of `uart_echo` on), as `input_uart` of the adapter gives them for
    /// one message (9600 baud 8N1). The runs below end 400000 cycles after
    /// the last input (chosen when simavr's receiver still took 11 bit times
    /// per byte and the echoes fell behind; emu#042 set the real 10).
    fn back_to_back(count: usize) -> Vec<u64> {
        let frame_ps = 10 * 1_000_000_000_000 / 9600;
        (0..count as u64)
            .map(|i| (2 * MS + i * frame_ps) / CYCLE)
            .collect()
    }

    fn test_byte(i: usize) -> u8 {
        (i * 7 + 3) as u8
    }

    #[test]
    fn uart_200_pending_bytes_all_echoed() {
        // emu#030 C1: one `uart` message of 200 bytes, all pending at once.
        // Before: 64 simavr timers, `pool is full`, 1 echo.
        let cycles = back_to_back(200);
        let inputs: Vec<String> = cycles
            .iter()
            .enumerate()
            .map(|(i, c)| format!("uart {c} {}", test_byte(i)))
            .collect();
        let end = cycles[199] + 400_000;
        let run = bridge_run(&firmware("uart_echo.hex"), &inputs, end);
        assert_eq!(run.code, Some(0), "{}", run.stderr);
        assert!(!run.stderr.contains("pool is full"), "{}", run.stderr);
        assert!(run.other.is_empty(), "{:?}", run.other);
        let bytes: Vec<u8> = run.uart.iter().map(|(_, b)| *b).collect();
        assert_eq!(bytes, (0..200).map(test_byte).collect::<Vec<_>>());
        // Each echo starts after its input frame (10 bits of 1664 cycles).
        for ((echo, _), input) in run.uart.iter().zip(&cycles) {
            assert!(*echo > input + 10 * 1664, "echo at {echo}, input {input}");
        }
    }

    /// Builds the test firmware `cli/tests/avr/<name>.c` to an ELF file in
    /// `dir`; returns its path.
    fn build_test_firmware(name: &str, dir: &Path) -> String {
        let out = dir.join(format!("{name}.elf"));
        let status =
            Command::new(root().join("downloads/avr/avr-gcc-15.2.0-x64-linux/bin/avr-gcc"))
                .args(["-mmcu=atmega328p", "-DF_CPU=16000000UL", "-Os", "-o"])
                .arg(&out)
                .arg(root().join(format!("cli/tests/avr/{name}.c")))
                .status()
                .unwrap();
        assert!(status.success(), "{name} does not build");
        out.display().to_string()
    }

    #[test]
    fn pin_100_pending_levels_all_reach_the_firmware() {
        // emu#030 C2: 100 levels on PD2, the firmware copies PD2 to PB0.
        let dir = std::env::temp_dir().join(format!("mspice-emu-030-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let elf = build_test_firmware("pin_echo", &dir);
        let levels: Vec<(u64, u8)> = (0..100u64)
            .map(|i| (1000 + i * 1000, u8::from(i % 2 == 0)))
            .collect();
        let inputs: Vec<String> = levels
            .iter()
            .map(|(c, l)| format!("pin {c} PD2 {l}"))
            .collect();
        let run = bridge_run(&elf, &inputs, 110_000);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(run.code, Some(0), "{}", run.stderr);
        assert!(!run.stderr.contains("pool is full"), "{}", run.stderr);
        assert_eq!(run.edges.len(), 100, "{:?}", run.edges);
        // Loop of the firmware: a few cycles from the input to the output.
        for ((cycle, pin, level), (input, expected)) in run.edges.iter().zip(&levels) {
            assert_eq!((pin.as_str(), *level), ("PB0", *expected));
            assert!(
                (*input..input + 20).contains(cycle),
                "edge at {cycle}, input at {input}"
            );
        }
    }

    #[test]
    fn uart_4097_pending_bytes_is_emu015() {
        // emu#030 C3
        let inputs: Vec<String> = (0..4097)
            .map(|i| format!("uart {} 65", 100_000 + i))
            .collect();
        let run = bridge_run(&firmware("uart_echo.hex"), &inputs, 200_000);
        assert_eq!(run.code, Some(1));
        assert_eq!(run.other, ["error EMU015 too many pending UART bytes"]);
        assert!(run.uart.is_empty(), "{:?}", run.uart);
    }

    #[test]
    fn pin_4097_pending_levels_is_emu015() {
        // emu#030 C4
        let inputs: Vec<String> = (0..4097)
            .map(|i| format!("pin {} PD2 {}", 100_000 + i, i % 2))
            .collect();
        let run = bridge_run(&firmware("uart_echo.hex"), &inputs, 200_000);
        assert_eq!(run.code, Some(1));
        assert_eq!(run.other, ["error EMU015 too many pending input levels"]);
    }

    #[test]
    fn discard_drops_only_the_pending_bytes_after_its_cycle() {
        // emu#030 C5: 100 pending bytes, discard after byte 49.
        let cycles = back_to_back(100);
        let mut inputs: Vec<String> = cycles
            .iter()
            .enumerate()
            .map(|(i, c)| format!("uart {c} {}", test_byte(i)))
            .collect();
        inputs.push(format!("discard {}", cycles[49]));
        let run = bridge_run(&firmware("uart_echo.hex"), &inputs, cycles[99] + 400_000);
        assert_eq!(run.code, Some(0), "{}", run.stderr);
        assert!(!run.stderr.contains("pool is full"), "{}", run.stderr);
        let bytes: Vec<u8> = run.uart.iter().map(|(_, b)| *b).collect();
        assert_eq!(bytes, (0..50).map(test_byte).collect::<Vec<_>>());
    }

    #[test]
    fn discard_of_all_pending_bytes_then_new_bytes_arrive() {
        // emu#030 edge case: discard everything, then 80 new bytes.
        let cycles = back_to_back(80);
        let mut inputs: Vec<String> = cycles.iter().map(|c| format!("uart {c} 0")).collect();
        inputs.push("discard 0".to_string());
        inputs.extend(
            cycles
                .iter()
                .enumerate()
                .map(|(i, c)| format!("uart {c} {}", test_byte(i))),
        );
        let run = bridge_run(&firmware("uart_echo.hex"), &inputs, cycles[79] + 400_000);
        assert_eq!(run.code, Some(0), "{}", run.stderr);
        assert!(!run.stderr.contains("pool is full"), "{}", run.stderr);
        let bytes: Vec<u8> = run.uart.iter().map(|(_, b)| *b).collect();
        assert_eq!(bytes, (0..80).map(test_byte).collect::<Vec<_>>());
    }

    // ------------------------------------------------ UART frame time (emu#042)

    /// Engine cycles of `count` bytes back to back at 115200 baud 8N1 (frame
    /// 86805555 ps, 1388.9 cycles) from cycle 100000.
    fn back_to_back_115200(count: usize) -> Vec<u64> {
        let frame_ps = 10 * 1_000_000_000_000 / 115_200;
        (0..count as u64)
            .map(|i| (100_000 * CYCLE + i * frame_ps) / CYCLE)
            .collect()
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mspice-emu-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn uart_1000_back_to_back_bytes_at_115200_all_echoed_in_step() {
        // emu#042 R1/R2: simavr 1.7 counts 11 bits per 8N1 frame; the bridge
        // sets the real 10. Before: echoes 2999 cycles apart, 474 of 1000
        // bytes lost in simavr's RX FIFO, lag 848311 cycles at the end.
        let dir = temp_dir("042-echo");
        let elf = build_test_firmware("uart_echo_115200", &dir);
        let cycles = back_to_back_115200(1000);
        let inputs: Vec<String> = cycles
            .iter()
            .enumerate()
            .map(|(i, c)| format!("uart {c} {}", test_byte(i)))
            .collect();
        let run = bridge_run(&elf, &inputs, cycles[999] + 20_000);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(run.code, Some(0), "{}", run.stderr);
        assert!(run.stderr.is_empty(), "{}", run.stderr);
        assert!(run.other.is_empty(), "{:?}", run.other);
        let bytes: Vec<u8> = run.uart.iter().map(|(_, b)| *b).collect();
        assert_eq!(bytes, (0..1000).map(test_byte).collect::<Vec<_>>());
        // Firmware frame: 10 bits of 136 cycles. Each echo starts within one
        // bit time after it: no drift.
        for ((echo, _), input) in run.uart.iter().zip(&cycles) {
            assert!(
                (input + 1360..input + 1360 + 136).contains(echo),
                "echo at {echo}, input {input}"
            );
        }
    }

    #[test]
    fn uart_rx_overrun_is_emu033_per_lost_byte() {
        // emu#042 R2: the firmware never reads; simavr's RX FIFO keeps 63
        // bytes, the 7 after them are lost and named, never silently.
        let dir = temp_dir("042-sink");
        let elf = build_test_firmware("uart_sink", &dir);
        let cycles = back_to_back_115200(70);
        let inputs: Vec<String> = cycles
            .iter()
            .enumerate()
            .map(|(i, c)| format!("uart {c} {}", test_byte(i)))
            .collect();
        let run = bridge_run(&elf, &inputs, cycles[69] + 20_000);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(run.code, Some(0), "{}", run.stderr);
        // simavr's own overrun message is replaced by EMU033.
        assert!(run.stderr.is_empty(), "{}", run.stderr);
        let expected: Vec<String> = (63..70)
            .map(|i| {
                format!(
                    "log EMU033 UART RX byte 0x{:02x} lost, receiver overrun",
                    test_byte(i)
                )
            })
            .collect();
        assert_eq!(run.other, expected);
    }

    #[test]
    fn uart_rx_overrun_is_a_warning_of_serve() {
        // emu#042: through the protocol, one `uart` message of 70 bytes.
        let dir = temp_dir("042-serve");
        let elf = build_test_firmware("uart_sink", &dir);
        let (child, mut client) = serve(&elf);
        client.pinmap_modes("atmega328p", &[("PD0", "in")]);
        client.send(&Message::Uart(Uart {
            t: 100_000 * CYCLE,
            pin: "PD0".to_string(),
            baud: 115_200,
            format: "8N1".to_string(),
            data: (0..70).map(test_byte).collect(),
        }));
        // Bytes from 6.25 ms to 12.2 ms.
        let step = client.advance(20 * MS).unwrap();
        assert_eq!(
            step,
            [Message::Stopped {
                at: 20 * MS,
                reason: StopReason::Horizon
            }]
        );
        let stderr = close(client, child);
        std::fs::remove_dir_all(&dir).unwrap();
        let expected: String = (63..70)
            .map(|i| {
                format!(
                    "warning EMU033: UART RX byte 0x{:02x} lost, receiver overrun\n",
                    test_byte(i)
                )
            })
            .collect();
        assert_eq!(stderr, expected);
    }
}
