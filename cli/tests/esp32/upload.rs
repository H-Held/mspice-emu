// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! emu#023 on the `esp32s3` target: chip enable `EN`, strapping pins,
//! ROM download mode. Part of the `esp32` test binary (CI job `emulators`
//! runs its `speed_medium` tests). Needs the QEMU build and the example
//! images like `esp32.rs`.
//!
//! ROM banner of the ESP32-S3 on UART0 (GPIO43) after each start:
//! `rst:0x1 (POWERON),boot:0x8 (SPI_FAST_FLASH_BOOT)` with GPIO0 high,
//! `boot:0x0 (DOWNLOAD(USB/UART0))` and `waiting for download` with GPIO0
//! low.

mod speed_medium {
    use std::process::Child;

    use crate::client::{Client, STEP};
    use crate::common::{finish, read_listening, spawn_in};
    use mspice_emu_bridge::protocol::{Encoding, Message};

    const US: u64 = 1_000_000;
    const MS: u64 = 1_000_000_000;
    const CHUNK: u64 = 20 * MS;
    const FLASH_BOOT: &str = "boot:0x8 (SPI_FAST_FLASH_BOOT)";
    const DOWNLOAD: &str = "boot:0x0 (DOWNLOAD(USB/UART0))\r\nwaiting for download";

    fn root() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
    }

    fn serve(firmware: &str) -> (Child, Client) {
        let firmware = format!("downloads/examples/esp32s3/{firmware}.bin");
        let mut child = spawn_in(
            &root(),
            &[
                "serve",
                "--target",
                "esp32s3",
                "--firmware",
                &firmware,
                "--encoding",
                "json",
            ],
        );
        let Ok(spec) = read_listening(&mut child) else {
            let (code, _, stderr) = finish(child);
            panic!("serve did not start (exit {code:?}): {stderr}");
        };
        let mut client = Client::connect(&spec, Encoding::Json);
        client.hello_with(&["uart"]);
        client.pinmap_modes(
            "esp32s3",
            &[
                ("GPIO2", "out"),
                ("GPIO43", "out"),
                ("EN", "in"),
                ("GPIO0", "in"),
                ("GPIO46", "in"),
            ],
        );
        (child, client)
    }

    fn close(mut client: Client, child: Child) -> String {
        client.bye();
        let (code, _, stderr) = finish(child);
        assert_eq!(code, Some(0), "{stderr}");
        stderr
    }

    fn input(client: &mut Client, t: u64, pin: &str, level: u8) {
        client.send(&Message::Edge {
            t,
            pin: pin.to_string(),
            level,
        });
    }

    /// Output events up to `end` in horizons of at most `step`.
    fn run(client: &mut Client, end: u64, step: u64, events: &mut Vec<Message>) {
        while client.accepted_time() < end {
            let until = (client.accepted_time() + step).min(end);
            for message in client.advance(until).unwrap() {
                if !matches!(message, Message::Stopped { .. }) {
                    events.push(message);
                }
            }
        }
    }

    /// UART0 text sent in `[from, to)`.
    fn text(events: &[Message], from: u64, to: u64) -> String {
        let bytes: Vec<u8> = events
            .iter()
            .filter_map(|message| match message {
                Message::Uart(uart) if uart.t >= from && uart.t < to => Some(uart.data.clone()),
                _ => None,
            })
            .flatten()
            .collect();
        String::from_utf8_lossy(&bytes).into_owned()
    }

    fn gpio2(events: &[Message]) -> Vec<(u64, u8)> {
        events
            .iter()
            .filter_map(|message| match message {
                Message::Edge { t, pin, level } if pin == "GPIO2" => Some((*t, *level)),
                _ => None,
            })
            .collect()
    }

    /// `blink` to 50 ms, EN low and GPIO0 `gpio0` at 50 ms, EN high at
    /// 60 ms, run to `end`, horizons of at most `step`. (Inputs after an
    /// early stop would be dropped, DRAFT.md section 7: all at 50 ms.)
    fn en_pulse(gpio0: u8, end: u64, step: u64) -> (Vec<Message>, String) {
        let (child, mut client) = serve("blink");
        let mut events = Vec::new();
        run(&mut client, 50 * MS, step, &mut events);
        input(&mut client, 50 * MS, "EN", 0);
        input(&mut client, 50 * MS, "GPIO0", gpio0);
        run(&mut client, 60 * MS, step, &mut events);
        input(&mut client, 60 * MS, "EN", 1);
        run(&mut client, end, step, &mut events);
        let stderr = close(client, child);
        (events, stderr)
    }

    #[test]
    fn gpio0_low_at_en_rise_enters_download_mode() {
        // R1 (positive): EN low holds the chip, GPIO0 low at the rising
        // edge selects the ROM download mode.
        let (events, _) = en_pulse(0, 100 * MS, CHUNK);
        assert!(text(&events, 0, 50 * MS).contains(FLASH_BOOT));
        // Chip off from 50 ms: GPIO2 reported low once, then quiet.
        let edges = gpio2(&events);
        let off: Vec<_> = edges.iter().filter(|(t, _)| *t >= 50 * MS).collect();
        assert!(
            off.is_empty() || off == [&(50 * MS, 0)],
            "GPIO2 after EN low: {off:?}"
        );
        assert_eq!(
            text(&events, 50 * MS, 60 * MS),
            "",
            "no output while EN is low"
        );
        let after = text(&events, 60 * MS, 100 * MS);
        assert!(after.contains(DOWNLOAD), "{after:?}");
        assert!(!after.contains(FLASH_BOOT), "{after:?}");
    }

    #[test]
    fn gpio0_high_at_en_rise_boots_the_flash_again() {
        // R1: the same pulse with GPIO0 high restarts the firmware.
        let (events, _) = en_pulse(1, 110 * MS, CHUNK);
        let after = text(&events, 60 * MS, 110 * MS);
        assert!(after.contains(FLASH_BOOT), "{after:?}");
        assert!(!after.contains("DOWNLOAD"), "{after:?}");
        // blink starts about 41 ms after the rise, at a whole millisecond
        // of its own clock (which starts at the rise).
        let restarted: Vec<_> = gpio2(&events)
            .into_iter()
            .filter(|(t, _)| *t > 60 * MS)
            .collect();
        assert!(restarted.len() >= 5, "{restarted:?}");
        for (t, _) in &restarted {
            assert!((t - 60 * MS) % MS <= 10 * US, "edge at {t} ps");
        }
    }

    #[test]
    fn en_pulse_does_not_depend_on_the_step_size() {
        // The reset runs at the EN edge, not at the end of a horizon.
        let (reference, _) = en_pulse(0, 80 * MS, CHUNK);
        assert!(text(&reference, 60 * MS, 80 * MS).contains(DOWNLOAD));
        let (other, _) = en_pulse(0, 80 * MS, 1_300 * US);
        assert_eq!(other, reference);
    }

    #[test]
    fn invalid_strapping_at_en_rise_is_emu050() {
        // R1 (negative): GPIO0 low and GPIO46 high is not a boot mode.
        let (child, mut client) = serve("blink");
        let mut events = Vec::new();
        run(&mut client, 10 * MS, CHUNK, &mut events);
        input(&mut client, 10 * MS, "EN", 0);
        input(&mut client, 10 * MS, "GPIO0", 0);
        input(&mut client, 10 * MS, "GPIO46", 1);
        run(&mut client, 20 * MS, CHUNK, &mut events);
        input(&mut client, 20 * MS, "EN", 1);
        client.send(&Message::Advance { until: 30 * MS });
        assert!(client.closes_within(STEP), "endpoint must close");
        let (code, _, stderr) = finish(child);
        assert_eq!(code, Some(1), "{stderr}");
        assert!(
            stderr.ends_with(
                "error EMU050: invalid strapping at EN rise: GPIO0=0 GPIO3=0 GPIO45=0 GPIO46=1\n"
            ),
            "{stderr}"
        );
    }

    #[test]
    fn strapping_inputs_at_time_zero_set_the_power_on_mode() {
        // R1: the start at time 0 latches the inputs of time 0.
        let (child, mut client) = serve("blink");
        input(&mut client, 0, "GPIO0", 0);
        let mut events = Vec::new();
        run(&mut client, 20 * MS, CHUNK, &mut events);
        close(client, child);
        assert!(text(&events, 0, 20 * MS).contains(DOWNLOAD));
        assert!(gpio2(&events).is_empty());
    }

    #[test]
    fn en_low_at_time_zero_holds_the_chip_until_it_rises() {
        let (child, mut client) = serve("blink");
        input(&mut client, 0, "EN", 0);
        let mut events = Vec::new();
        run(&mut client, 10 * MS, CHUNK, &mut events);
        assert!(events.is_empty(), "{events:?}");
        input(&mut client, 10 * MS, "EN", 1);
        run(&mut client, 60 * MS, CHUNK, &mut events);
        close(client, child);
        let banner = text(&events, 10 * MS, 60 * MS);
        assert!(banner.starts_with("ESP-ROM:esp32s3"), "{banner:?}");
        assert!(banner.contains(FLASH_BOOT), "{banner:?}");
        assert!(!gpio2(&events).is_empty());
    }
}
