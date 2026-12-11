// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! Target `esp32` (ESP32, emu#021) through `mspice-emu serve`: the same QEMU
//! as `esp32s3` (machine `esp32`), the ROM images of
//! `scripts/fetch-esp32-rom.sh`, ESP-IDF examples of `examples/esp32/`.
//! Module of `esp32.rs`, so the CI job `emulators` runs its `speed_medium`
//! tests with the ESP32-S3 ones.

use std::path::Path;
use std::process::Command;

use super::common::{finish, spawn_in};
use super::{PROGRAM, root, temp_dir, touch};

const ROMS: [&str; 2] = [
    "downloads/esp32/rom/esp32-v3-rom.bin",
    "downloads/esp32/rom/esp32-v3-rom-app.bin",
];

/// Exit code, stdout, stderr of `serve --target esp32 ...` in `dir`.
fn serve_in(dir: &Path, firmware: Option<&str>) -> (Option<i32>, String, String) {
    let mut args = vec!["serve", "--target", "esp32"];
    if let Some(firmware) = firmware {
        args.extend(["--firmware", firmware]);
    }
    finish(spawn_in(dir, &args))
}

/// Flash image with a bootloader header at `at`: magic, chip ID at
/// offset 12 (ESP32 bootloader at 0x1000, ESP32-S3 at 0).
fn image(size: usize, at: usize, magic: u8, chip: u8) -> Vec<u8> {
    let mut bytes = vec![0xFF; size];
    bytes[at] = magic;
    bytes[at + 12] = chip;
    bytes[at + 13] = 0;
    bytes
}

// ---------------------------------------------------------------- fast

#[test]
fn missing_build_or_rom_is_emu008() {
    // R4: QEMU, then each ROM image, named in the order the target needs.
    let dir = temp_dir("esp32-files");
    let mut stderrs = Vec::new();
    for files in [&[][..], &[PROGRAM][..], &[PROGRAM, ROMS[0]][..]] {
        touch(&dir, files);
        stderrs.push(serve_in(&dir, Some("blink.bin")));
    }
    std::fs::remove_dir_all(&dir).unwrap();
    let expected = [PROGRAM, ROMS[0], ROMS[1]].map(|file| {
        (
            Some(1),
            String::new(),
            format!("error EMU008: target 'esp32' needs '{file}'; run scripts/fetch-esp32.sh\n"),
        )
    });
    assert_eq!(stderrs, expected);
}

#[test]
fn missing_firmware_option_is_emu006() {
    let (code, stdout, stderr) = serve_in(&root(), None);
    assert_eq!((code, stdout.as_str()), (Some(2), ""));
    assert_eq!(
        stderr,
        "error EMU006: target 'esp32' needs '--firmware <file>'\n"
    );
}

#[test]
fn esp32s3_image_on_esp32_is_emu018() {
    // C8: an ESP32-S3 image (header at 0, chip ID 9) on target esp32, and
    // the reverse; chip ID 9 at 0x1000 is no ESP32 image either. A header at
    // 0x1000 with chip ID 0 passes the check on esp32 (the empty QEMU
    // stand-in then cannot start).
    let dir = temp_dir("esp32-image");
    touch(&dir, &[PROGRAM, ROMS[0], ROMS[1], super::ROM]);
    let mib = 1 << 20;
    let boot = 0x1000;
    std::fs::write(dir.join("s3.bin"), image(4 * mib, 0, 0xE9, 9)).unwrap();
    std::fs::write(dir.join("chip9.bin"), image(4 * mib, boot, 0xE9, 9)).unwrap();
    std::fs::write(dir.join("esp32.bin"), image(4 * mib, boot, 0xE9, 0)).unwrap();
    std::fs::write(dir.join("at0.bin"), image(4 * mib, 0, 0xE9, 0)).unwrap();
    std::fs::write(dir.join("nomagic.bin"), image(4 * mib, boot, 0x00, 0)).unwrap();
    std::fs::write(dir.join("3mib.bin"), image(3 * mib, boot, 0xE9, 0)).unwrap();
    let s3_on_esp32 = serve_in(&dir, Some("s3.bin"));
    let chip9 = serve_in(&dir, Some("chip9.bin"));
    let at0 = serve_in(&dir, Some("at0.bin"));
    let nomagic = serve_in(&dir, Some("nomagic.bin"));
    let size = serve_in(&dir, Some("3mib.bin"));
    let ok = serve_in(&dir, Some("esp32.bin"));
    let esp32_on_s3 = finish(spawn_in(
        &dir,
        &["serve", "--target", "esp32s3", "--firmware", "esp32.bin"],
    ));
    std::fs::remove_dir_all(&dir).unwrap();
    let invalid = |name: &str, chip: &str| {
        (
            Some(1),
            String::new(),
            format!("error EMU018: firmware '{name}' is not a valid {chip} flash image\n"),
        )
    };
    assert_eq!(s3_on_esp32, invalid("s3.bin", "ESP32"));
    assert_eq!(chip9, invalid("chip9.bin", "ESP32"));
    assert_eq!(at0, invalid("at0.bin", "ESP32"));
    assert_eq!(nomagic, invalid("nomagic.bin", "ESP32"));
    assert_eq!(size, invalid("3mib.bin", "ESP32"));
    assert_eq!(esp32_on_s3, invalid("esp32.bin", "ESP32-S3"));
    assert_eq!(ok.0, Some(1));
    assert!(!ok.2.contains("EMU018"), "{}", ok.2);
}

#[test]
fn list_targets_status_follows_the_build() {
    // C1: esp32 next to esp32s3; available only with QEMU and both ROMs.
    let dir = temp_dir("esp32-list");
    let status = |dir: &Path| {
        let output = Command::new(env!("CARGO_BIN_EXE_mspice-emu"))
            .current_dir(dir)
            .arg("list-targets")
            .output()
            .unwrap();
        let stdout = String::from_utf8(output.stdout).unwrap();
        let lines: Vec<&str> = stdout.lines().collect();
        let at = lines
            .iter()
            .position(|line| line.starts_with("esp32 "))
            .unwrap();
        assert!(lines[at + 1].starts_with("esp32s3 "), "{stdout}");
        lines[at].to_string()
    };
    let before = status(&dir);
    touch(&dir, &[PROGRAM, ROMS[0]]);
    let one_rom = status(&dir);
    touch(&dir, &[ROMS[1]]);
    let after = status(&dir);
    std::fs::remove_dir_all(&dir).unwrap();
    let line =
        |status: &str| format!("esp32          ESP32                     QEMU       {status}");
    assert_eq!(before, line("not built"));
    assert_eq!(one_rom, line("not built"));
    assert_eq!(after, line("available"));
}

// ---------------------------------------------------------------- QEMU

// QEMU and the examples build only on Linux here (scripts/build-qemu.sh).
#[cfg(target_os = "linux")]
mod speed_medium {
    use std::process::Child;

    use super::super::client::{Client, STEP};
    use super::*;
    use mspice_emu_bridge::protocol::{Encoding, Message, Polarity, Pwm, Uart};

    const US: u64 = 1_000_000;
    const MS: u64 = 1_000_000_000;
    /// Longest horizon of one `advance`.
    const CHUNK: u64 = 20 * MS;
    /// ROM banner on UART0 TX (GPIO1), unmapped in most tests.
    const BANNER_WARNING: &str = "warning EMU014: pin GPIO1 is not mapped, change ignored\n";

    fn firmware(name: &str) -> String {
        format!("downloads/examples/esp32/{name}.bin")
    }

    /// Runs `serve --target esp32` for `firmware`; the process and a client
    /// after the handshake with `capabilities`.
    fn serve(firmware: &str, capabilities: &[&str]) -> (Child, Client) {
        let mut child = spawn_in(
            &root(),
            &[
                "serve",
                "--target",
                "esp32",
                "--firmware",
                firmware,
                "--encoding",
                "json",
            ],
        );
        let Ok(spec) = super::super::common::read_listening(&mut child) else {
            let (code, _, stderr) = finish(child);
            panic!("serve did not start (exit {code:?}): {stderr}");
        };
        let mut client = Client::connect(&spec, Encoding::Json);
        let hello = client.hello_with(capabilities);
        // Test-Change TC-028-2: `power` offered too (emu#028 R1).
        assert_eq!(hello.capabilities, ["power", "pwm", "uart"]);
        (child, client)
    }

    /// Ends the session with `bye`; the stderr of `serve`.
    fn close(mut client: Client, child: Child) -> String {
        client.bye();
        let (code, _, stderr) = finish(child);
        assert_eq!(code, Some(0), "{stderr}");
        stderr
    }

    /// Output events of `advance` steps of at most `step` ps from `*t_acc`
    /// up to `end`.
    fn run_in_steps(client: &mut Client, t_acc: &mut u64, end: u64, step: u64) -> Vec<Message> {
        let mut events = Vec::new();
        while *t_acc < end {
            let step = client.advance((*t_acc + step).min(end)).unwrap();
            for message in step {
                match message {
                    Message::Stopped { at, .. } => *t_acc = at,
                    other => events.push(other),
                }
            }
        }
        events
    }

    fn run_to(client: &mut Client, end: u64) -> Vec<Message> {
        run_in_steps(client, &mut 0, end, CHUNK)
    }

    fn edges(events: &[Message], pin: &str) -> Vec<(u64, u8)> {
        events
            .iter()
            .filter_map(|message| match message {
                Message::Edge { t, pin: p, level } if p == pin => Some((*t, *level)),
                _ => None,
            })
            .collect()
    }

    fn pwms(events: &[Message]) -> Vec<Pwm> {
        events
            .iter()
            .filter_map(|message| match message {
                Message::Pwm(pwm) => Some(pwm.clone()),
                _ => None,
            })
            .collect()
    }

    /// `uart` messages after the ROM banner (which ends with "\r\n").
    fn app_uarts(events: &[Message]) -> Vec<Uart> {
        let all: Vec<Uart> = events
            .iter()
            .filter_map(|message| match message {
                Message::Uart(uart) => Some(uart.clone()),
                _ => None,
            })
            .collect();
        let bytes: Vec<u8> = all.iter().flat_map(|uart| uart.data.clone()).collect();
        let mut skip = bytes
            .windows(2)
            .rposition(|pair| pair == b"\r\n")
            .map_or(0, |n| n + 2);
        let mut out = Vec::new();
        for uart in all {
            if skip >= uart.data.len() {
                skip -= uart.data.len();
                continue;
            }
            assert_eq!(skip, 0, "test bug: banner end inside a message");
            out.push(uart);
        }
        out
    }

    #[test]
    fn serve_starts_and_stops_qemu() {
        // C1
        let output = Command::new(env!("CARGO_BIN_EXE_mspice-emu"))
            .current_dir(root())
            .arg("list-targets")
            .output()
            .unwrap();
        let list = String::from_utf8(output.stdout).unwrap();
        assert!(
            list.contains(
                "esp32          ESP32                     QEMU       available\n\
                 esp32s3        ESP32-S3                  QEMU       available\n"
            ),
            "{list}"
        );
        let (child, mut client) = serve(&firmware("blink"), &[]);
        client.pinmap_modes("esp32", &[("GPIO2", "out")]);
        close(client, child);
    }

    #[test]
    fn output_on_gpio34_to_gpio39_is_p0010() {
        // C2, R1: input-only pins; `in` is not offered either (no GPIO input
        // model, as on esp32s3); GPIO33 is an output.
        for (pin, mode, text) in [
            (
                "GPIO34",
                "out",
                "invalid value for 'pin' in 'pinmap': GPIO34 is input-only on esp32",
            ),
            (
                "GPIO39",
                "out",
                "invalid value for 'pin' in 'pinmap': GPIO39 is input-only on esp32",
            ),
            (
                "GPIO36",
                "in",
                "invalid value for 'pins[0].mode' in 'pinmap': mode 'in' not offered by pin 'GPIO36'",
            ),
            ("GPIO24", "out", "unknown pin 'GPIO24' for target 'esp32'"),
        ] {
            let (child, mut client) = serve(&firmware("blink"), &[]);
            client.pinmap_modes("esp32", &[(pin, mode)]);
            let (code, got) = client.expect_error(STEP);
            let expected = if pin == "GPIO24" { "P0002" } else { "P0010" };
            assert_eq!((code.as_str(), got.as_str()), (expected, text), "{pin}");
            let (exit, _, _) = finish(child);
            assert_eq!(exit, Some(1), "{pin}");
        }
        let (child, mut client) = serve(&firmware("blink"), &[]);
        client.pinmap_modes("esp32", &[("GPIO33", "out"), ("GPIO3", "in")]);
        client.advance(MS).unwrap();
        close(client, child);
    }

    /// `(t, level)` edges of one pin.
    type Edges = Vec<(u64, u8)>;

    /// Edges of `blink` on GPIO2 and GPIO33 up to 60 ms, `advance` horizons
    /// of at most `step` ps.
    fn blink_edges(step: u64) -> (Edges, Edges, String) {
        let (child, mut client) = serve(&firmware("blink"), &[]);
        client.pinmap_modes("esp32", &[("GPIO2", "out"), ("GPIO33", "out")]);
        let events = run_in_steps(&mut client, &mut 0, 60 * MS, step);
        let stderr = close(client, child);
        (edges(&events, "GPIO2"), edges(&events, "GPIO33"), stderr)
    }

    #[test]
    fn blink_reports_waiti_idle_without_clock() {
        // emu#028 R2 on the ESP32: WAITI of the idle task between the
        // 1 ms blink timer interrupts; no clock model, so no `clock_hz`.
        let (child, mut client) = serve(&firmware("blink"), &["power"]);
        client.pinmap_modes("esp32", &[("GPIO2", "out")]);
        let events = run_in_steps(&mut client, &mut 0, 60 * MS, CHUNK);
        close(client, child);
        let trace = super::super::common::power_lines(&events);
        assert_eq!(trace.first().map(String::as_str), Some("0 cpu active"));
        let idle = trace
            .iter()
            .filter(|line| line.ends_with(" cpu idle"))
            .count();
        let active = trace
            .iter()
            .filter(|line| line.ends_with(" cpu active"))
            .count();
        assert!(idle >= 10, "{trace:?}");
        // Strictly alternating, starting active.
        assert!(active == idle || active == idle + 1, "{trace:?}");
        for pair in trace.windows(2) {
            assert_ne!(
                pair[0].split(' ').nth(2),
                pair[1].split(' ').nth(2),
                "{trace:?}"
            );
        }
    }

    #[test]
    fn blink_toggles_gpio2_every_millisecond() {
        // C3: period of the firmware (1 ms) within 1 us per edge pair.
        let (gpio2, gpio33, stderr) = blink_edges(CHUNK);
        assert!(gpio2.len() >= 10, "{gpio2:?}");
        for (n, pair) in gpio2.windows(2).enumerate() {
            let period = pair[1].0 - pair[0].0;
            assert!(
                period.abs_diff(MS) <= US,
                "edge {n}: {period} ps apart, expected 1 ms: {gpio2:?}"
            );
            assert_ne!(pair[0].1, pair[1].1, "levels alternate: {gpio2:?}");
        }
        assert_eq!(gpio2[0].1, 1, "first edge rising");
        // GPIO33 (GPIO_OUT1) follows GPIO2 within a few instructions.
        assert_eq!(gpio33.len(), gpio2.len(), "{gpio33:?}");
        for ((t2, l2), (t33, l33)) in gpio2.iter().zip(&gpio33) {
            assert_eq!(l2, l33);
            assert!(t33 > t2 && t33 - t2 < US, "GPIO2 {t2} ps, GPIO33 {t33} ps");
        }
        assert_eq!(stderr, BANNER_WARNING);
    }

    #[test]
    fn events_do_not_depend_on_the_step_size() {
        let (reference, _, _) = blink_edges(CHUNK);
        assert!(!reference.is_empty());
        for step in [60 * MS, 7_300 * US, 999 * US] {
            assert_eq!(blink_edges(step).0, reference, "step {step} ps");
        }
    }

    #[test]
    fn blink_runs_are_identical() {
        assert_eq!(blink_edges(CHUNK), blink_edges(CHUNK));
    }

    /// R2: high speed channel 0 on GPIO4, 5000 Hz, 50 %; low speed channel
    /// 1 on GPIO5, 1000 Hz, 25 %. One timer tick of 1.953125 / 80 MHz
    /// (24414 ps) and 78.125 / 80 MHz (976563 ps) tolerance.
    #[test]
    fn ledc_is_one_pwm_message_per_channel() {
        let (child, mut client) = serve(&firmware("ledc"), &["pwm"]);
        client.pinmap_modes("esp32", &[("GPIO4", "out"), ("GPIO5", "out")]);
        let events = run_to(&mut client, 60 * MS);
        close(client, child);
        let pwms = pwms(&events);
        assert_eq!(pwms.len(), 2, "{events:?}");
        let check = |pwm: &Pwm, pin: &str, channel: &str, period: u64, high: u64, tick: u64| {
            assert_eq!((pwm.pin.as_str(), pwm.channel.as_str()), (pin, channel));
            assert_eq!(pwm.polarity, Polarity::High);
            assert!(
                pwm.period_ps.abs_diff(period) <= tick,
                "{pin}: period {} ps, expected {period} ps",
                pwm.period_ps
            );
            assert!(
                pwm.high_ps.abs_diff(high) <= tick,
                "{pin}: high {} ps, expected {high} ps",
                pwm.high_ps
            );
        };
        check(&pwms[0], "GPIO4", "ledc_hs0", 200 * US, 100 * US, 24_414);
        check(&pwms[1], "GPIO5", "ledc_ls1", MS, 250 * US, 976_563);
        assert!(edges(&events, "GPIO4").is_empty(), "{events:?}");
        assert!(edges(&events, "GPIO5").is_empty(), "{events:?}");
    }

    #[test]
    fn ledc_without_pwm_capability_is_edges() {
        let (child, mut client) = serve(&firmware("ledc"), &[]);
        client.pinmap_modes("esp32", &[("GPIO4", "out")]);
        let events = run_to(&mut client, 60 * MS);
        close(client, child);
        let all = edges(&events, "GPIO4");
        assert!(!all.is_empty(), "{events:?}");
        let start = all[0].0;
        let edges: Vec<_> = all
            .into_iter()
            .filter(|(t, _)| *t <= start + 3 * 200 * US)
            .collect();
        assert_eq!(edges.len(), 7, "{edges:?}");
        for (n, (t, level)) in edges.iter().enumerate() {
            let k = n as u64 / 2;
            let expected = start + k * 200 * US + if n % 2 == 1 { 100 * US } else { 0 };
            assert!(
                t.abs_diff(expected) <= 24_414,
                "edge {n} at {t} ps, expected {expected} ps"
            );
            assert_eq!(*level, u8::from(n % 2 == 0), "edge {n}");
        }
    }

    #[test]
    fn idle_ledc_without_channel_and_unmodelled_write() {
        // Timer runs, channel never started: no PWM, no edge. One RMT write:
        // EMU017 once (unimplemented device of the esp32 machine).
        let (child, mut client) = serve(&firmware("idle"), &["pwm"]);
        client.pinmap_modes("esp32", &[("GPIO4", "out")]);
        let events = run_to(&mut client, 80 * MS);
        let stderr = close(client, child);
        assert!(events.is_empty(), "{events:?}");
        assert_eq!(
            stderr,
            format!(
                "{BANNER_WARNING}\
                 warning EMU017: write to unmodelled register 0x3ff560a0 ignored\n"
            )
        );
    }

    /// Bit time of 115200 baud from APB 80 MHz: divider 694 + 7/16, as on
    /// esp32s3: 8680469 ps, baud 115201 (rounded).
    const BIT: u64 = 8_680_469;
    const BIT_EXACT: u64 = 8_680_556;

    /// `uart_echo`: runs until `>`, sends `echo` 2 ms later back to back
    /// at `baud`, runs 10 ms more. TX messages after the banner.
    fn uart_echo(echo: &[u8], baud: u64) -> (Vec<Uart>, String) {
        let (child, mut client) = serve(&firmware("uart_echo"), &["uart"]);
        client.pinmap_modes("esp32", &[("GPIO1", "out"), ("GPIO3", "in")]);
        let mut t_acc = 0;
        let mut events = Vec::new();
        // 1 ms steps: the input must start after the last horizon.
        while !app_uarts(&events).iter().any(|uart| uart.data == b">") {
            let end = t_acc + MS;
            events.extend(run_in_steps(&mut client, &mut t_acc, end, MS));
        }
        let gt = app_uarts(&events)
            .iter()
            .find(|uart| uart.data == b">")
            .unwrap()
            .t;
        let start = gt + 2 * MS;
        assert!(start > t_acc, "test bug: input before t_acc");
        client.send(&Message::Uart(Uart {
            t: start,
            pin: "GPIO3".to_string(),
            baud,
            format: "8N1".to_string(),
            data: echo.to_vec(),
        }));
        events.extend(run_in_steps(
            &mut client,
            &mut t_acc,
            start + 10 * MS,
            CHUNK,
        ));
        let stderr = close(client, child);
        (app_uarts(&events), stderr)
    }

    /// One byte per entry: (start bit time, byte).
    fn bytes(uarts: &[Uart]) -> Vec<(u64, u8)> {
        let mut out = Vec::new();
        for uart in uarts {
            let frame = 10 * 1_000_000_000_000 / uart.baud;
            for (n, byte) in uart.data.iter().enumerate() {
                out.push((uart.t + n as u64 * frame, *byte));
            }
        }
        out
    }

    #[test]
    fn uart_echo_returns_bytes_at_the_bit_time() {
        // C4
        let (uarts, stderr) = uart_echo(b"ABC", 115_200);
        let all = bytes(&uarts);
        let text: Vec<u8> = all.iter().map(|(_, b)| *b).collect();
        assert_eq!(text, b"<>ABC", "{uarts:?}");
        for uart in &uarts {
            assert_eq!((uart.pin.as_str(), uart.format.as_str()), ("GPIO1", "8N1"));
            assert_eq!(uart.baud, 115_201, "divider 694 + 7/16");
        }
        for pair in all[2..].windows(2) {
            let gap = pair[1].0 - pair[0].0;
            assert!(
                gap.abs_diff(10 * BIT_EXACT) <= US,
                "byte gap {gap} ps, expected {} ps",
                10 * BIT_EXACT
            );
            assert_eq!(gap, 10 * BIT, "divider 694 + 7/16");
        }
        assert_eq!(stderr, "");
    }

    /// Levels of the TX line from the `uart` messages: (t, level) changes,
    /// idle high, 8N1 frames.
    fn waveform(uarts: &[Uart]) -> Vec<(u64, u8)> {
        let mut levels = Vec::new();
        for (t, byte) in bytes(uarts) {
            let bit = 1_000_000_000_000 / uarts[0].baud;
            let frame = std::iter::once(0)
                .chain((0..8).map(|n| (byte >> n) & 1))
                .chain(std::iter::once(1));
            for (n, level) in frame.enumerate() {
                levels.push((t + n as u64 * bit, level));
            }
        }
        levels
    }

    /// Engine-side receiver at `baud`: waits for a falling edge, samples
    /// each bit in its middle (8N1).
    fn decode(levels: &[(u64, u8)], baud: u64) -> Vec<u8> {
        let level_at = |t: u64| {
            levels
                .iter()
                .rev()
                .find(|(at, _)| *at <= t)
                .map_or(1, |(_, level)| *level)
        };
        let bit = 1_000_000_000_000 / baud;
        let mut out = Vec::new();
        let mut t = 0;
        while let Some((start, _)) = levels.iter().find(|(at, level)| *at >= t && *level == 0) {
            let mut byte = 0u8;
            for n in 0..8 {
                byte |= level_at(start + bit * (n + 1) + bit / 2) << n;
            }
            out.push(byte);
            t = start + bit * 9 + bit / 2;
        }
        out
    }

    #[test]
    fn uart_at_the_wrong_baud_gives_other_bytes() {
        // C5: the engine side decodes the TX line; at the reported baud it
        // gets the sent bytes, at a wrong baud other bytes.
        let (uarts, _) = uart_echo(b"ABC", 115_200);
        let levels = waveform(&uarts);
        assert_eq!(decode(&levels, uarts[0].baud), b"<>ABC");
        for wrong in [57_600, 230_400] {
            assert_ne!(decode(&levels, wrong), b"<>ABC", "{wrong} baud");
        }
    }

    // ------------------------------------------------------------ ROM

    /// Temporary copy of `scripts/fetch.sh` and `scripts/fetch-esp32-rom.sh`
    /// that downloads from the fetched ROM folder; `edit` changes the
    /// copied ROM script. Exit code, stdout, stderr, files present after.
    fn fetch_rom_copy(
        name: &str,
        edit: impl Fn(String) -> String,
    ) -> (Option<i32>, String, String, bool) {
        let dir = temp_dir(name);
        std::fs::create_dir_all(dir.join("scripts")).unwrap();
        std::fs::copy(
            root().join("scripts/fetch.sh"),
            dir.join("scripts/fetch.sh"),
        )
        .unwrap();
        let script = std::fs::read_to_string(root().join("scripts/fetch-esp32-rom.sh")).unwrap();
        let base = format!(
            "ROM_BASE=file://{}",
            root()
                .join("downloads/esp32/rom")
                .canonicalize()
                .unwrap()
                .display()
        );
        let script = script
            .lines()
            .map(|line| {
                if line.starts_with("ROM_BASE=") {
                    base.clone()
                } else {
                    line.to_string()
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        std::fs::write(dir.join("scripts/fetch-esp32-rom.sh"), edit(script)).unwrap();
        let output = Command::new("sh")
            .arg("scripts/fetch-esp32-rom.sh")
            .current_dir(&dir)
            .output()
            .unwrap();
        let present = ROMS.iter().all(|rom| dir.join(rom).is_file());
        std::fs::remove_dir_all(&dir).unwrap();
        (
            output.status.code(),
            String::from_utf8(output.stdout).unwrap(),
            String::from_utf8(output.stderr).unwrap(),
            present,
        )
    }

    #[test]
    fn rom_hashes_match_the_pinned_values() {
        // C6: the fetched ROM images have the SHA-256 pinned in the script.
        let (code, stdout, stderr, present) = fetch_rom_copy("esp32-rom-ok", |script| script);
        assert_eq!(
            (code, stdout.as_str(), stderr.as_str(), present),
            (
                Some(0),
                "fetch: downloads/esp32/rom/esp32-v3-rom.bin downloaded\n\
                 fetch: downloads/esp32/rom/esp32-v3-rom-app.bin downloaded\n",
                "",
                true
            )
        );
    }

    #[test]
    fn wrong_pinned_rom_hash_is_fetch001() {
        // C7: a wrong pinned hash in a temp copy: FETCH001, no ROM kept.
        let zeros = "0".repeat(64);
        let (code, stdout, stderr, present) = fetch_rom_copy("esp32-rom-bad", |script| {
            script
                .lines()
                .map(|line| {
                    if line.starts_with("ROM_SHA=") {
                        format!("ROM_SHA={zeros}")
                    } else {
                        line.to_string()
                    }
                })
                .collect::<Vec<_>>()
                .join("\n")
        });
        assert_eq!((code, stdout.as_str(), present), (Some(1), "", false));
        assert_eq!(
            stderr,
            format!(
                "error FETCH001: sha256 mismatch for downloads/esp32/rom/esp32-v3-rom.bin: \
                 expected {zeros}, got 9115bbcd03da9f54d3baca5ad94d588a43da54ed332347137ba3dc9010df258b\n"
            )
        );
    }
}
