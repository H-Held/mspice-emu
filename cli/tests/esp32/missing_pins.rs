// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! emu#044 on the `esp32` target: writes to the bits of GPIOs the ESP32 does
//! not have (GPIO24, GPIO28 to GPIO31) give no `edge` and do not end the
//! session. Module of `esp32.rs` (CI job `emulators`). Firmware
//! `examples/esp32/missing_pins`: enables the missing pins, writes all bits
//! of `GPIO_OUT` and `GPIO_OUT1` (GPIO4 and GPIO33 are the only outputs),
//! writes the missing bits through every enable and output register, clears
//! the outputs, prints "missing_pins done", then GPIO4 toggles every 10 ms
//! from a whole 10 ms.

mod speed_medium {
    use std::collections::BTreeSet;
    use std::process::Child;

    use crate::client::Client;
    use crate::common::{finish, read_listening, spawn_in};
    use mspice_emu_bridge::protocol::{Encoding, Message};

    const US: u64 = 1_000_000;
    const MS: u64 = 1_000_000_000;
    const PERIOD: u64 = 10 * MS;
    const FIRMWARE: &str = "downloads/examples/esp32/missing_pins.bin";
    const MISSING: [&str; 5] = ["GPIO24", "GPIO28", "GPIO29", "GPIO30", "GPIO31"];

    fn serve() -> (Child, Client) {
        let mut child = spawn_in(
            &crate::root(),
            &[
                "serve",
                "--target",
                "esp32",
                "--firmware",
                FIRMWARE,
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
            "esp32",
            &[("GPIO1", "out"), ("GPIO4", "out"), ("GPIO33", "out")],
        );
        (child, client)
    }

    /// `missing_pins` to 100 ms in horizons of 20 ms; events and stderr.
    fn missing_run() -> (Vec<Message>, String) {
        let (child, mut client) = serve();
        let mut events = Vec::new();
        while client.accepted_time() < 100 * MS {
            let until = client.accepted_time() + 20 * MS;
            for message in client.advance(until).unwrap() {
                if !matches!(message, Message::Stopped { .. }) {
                    events.push(message);
                }
            }
        }
        client.bye();
        let (code, _, stderr) = finish(child);
        assert_eq!(code, Some(0), "{stderr}");
        (events, stderr)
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

    fn text(events: &[Message]) -> String {
        let bytes: Vec<u8> = events
            .iter()
            .filter_map(|message| match message {
                Message::Uart(uart) => Some(uart.data.clone()),
                _ => None,
            })
            .flatten()
            .collect();
        String::from_utf8_lossy(&bytes).into_owned()
    }

    #[test]
    fn writes_to_missing_pins_report_only_real_pins() {
        // R1 and the edge case: GPIO_OUT and GPIO_OUT1 written with all bits,
        // the missing pins enabled and written through W1TS/W1TC and plain
        // writes: only GPIO4 and GPIO33 give edges, high then low; no error,
        // no warning.
        let (events, stderr) = missing_run();
        assert_eq!(stderr, "");
        let pins: BTreeSet<&str> = events
            .iter()
            .filter_map(|message| match message {
                Message::Edge { pin, .. } => Some(pin.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(pins, BTreeSet::from(["GPIO33", "GPIO4"]), "{events:?}");
        for pin in MISSING {
            assert!(edges(&events, pin).is_empty(), "{pin}");
        }
        let gpio4 = edges(&events, "GPIO4");
        let gpio33 = edges(&events, "GPIO33");
        assert_eq!(gpio33.iter().map(|(_, l)| *l).collect::<Vec<_>>(), [1, 0]);
        assert_eq!(gpio4[0].1, 1, "{gpio4:?}");
        assert_eq!(gpio4[1].1, 0, "{gpio4:?}");
        // GPIO_OUT before GPIO_OUT1 for both the set and the clear.
        assert!(gpio4[0].0 < gpio33[0].0 && gpio33[0].0 < gpio4[1].0);
        assert!(gpio4[1].0 < gpio33[1].0, "{gpio4:?} {gpio33:?}");
        assert!(
            text(&events).contains("missing_pins done\r\n"),
            "{:?}",
            text(&events)
        );
    }

    #[test]
    fn session_goes_on_after_writes_to_missing_pins() {
        // R1, R2: after the writes, GPIO4 (a real pin) keeps toggling every
        // 10 ms +- 1 us with alternating levels until the end of the run.
        let (events, _) = missing_run();
        let periodic = edges(&events, "GPIO4")[2..].to_vec();
        assert!(periodic.len() >= 8, "{periodic:?}");
        assert_eq!(periodic[0].1, 1, "{periodic:?}");
        for pair in periodic.windows(2) {
            let gap = pair[1].0 - pair[0].0;
            assert!(gap.abs_diff(PERIOD) <= US, "gap {gap} ps: {periodic:?}");
            assert_ne!(pair[0].1, pair[1].1, "levels alternate: {periodic:?}");
        }
        assert!(periodic.last().unwrap().0 > 90 * MS, "{periodic:?}");
    }
}
