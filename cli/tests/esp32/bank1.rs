// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! emu#038 on the `esp32s3` target: GPIO32 to GPIO48 as plain outputs
//! (`GPIO_OUT1`, `GPIO_ENABLE1`, `GPIO_IN1`). Module of `esp32.rs` (CI job
//! `emulators`). Firmware `examples/esp32s3/gpio_bank1`: register check on
//! UART0, a write to the missing GPIO22, then GPIO40 and GPIO36 toggle
//! every 10 ms from a whole 10 ms, GPIO48 the opposite way.

mod speed_medium {
    use std::process::Child;

    use crate::client::Client;
    use crate::common::{finish, read_listening, spawn_in};
    use mspice_emu_bridge::protocol::{Encoding, Message};

    const US: u64 = 1_000_000;
    const MS: u64 = 1_000_000_000;
    const PERIOD: u64 = 10 * MS;
    const FIRMWARE: &str = "downloads/examples/esp32s3/gpio_bank1.bin";
    /// C4: GPIO_OUT1 after W1TS (GPIO36, GPIO40, GPIO48) and W1TC (GPIO40),
    /// GPIO_ENABLE1 of the three outputs, GPIO_IN1 loops the outputs back.
    const REGISTERS: &str = "OUT1=00010010 ENABLE1=00010110 IN1=00010010";

    fn serve() -> (Child, Client) {
        let mut child = spawn_in(
            &crate::root(),
            &[
                "serve",
                "--target",
                "esp32s3",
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
            "esp32s3",
            &[
                ("GPIO36", "out"),
                ("GPIO40", "out"),
                ("GPIO48", "out"),
                ("GPIO43", "out"),
                ("EN", "in"),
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

    /// `gpio_bank1` to 150 ms; events and stderr.
    fn bank1_run() -> (Vec<Message>, String) {
        let (child, mut client) = serve();
        let mut events = Vec::new();
        run(&mut client, 150 * MS, 20 * MS, &mut events);
        let stderr = close(client, child);
        (events, stderr)
    }

    /// The periodic edges of `pin`: those after the two edges of the register
    /// check.
    fn periodic(events: &[Message], pin: &str) -> Vec<(u64, u8)> {
        let all = edges(events, pin);
        assert!(all.len() > 2, "{pin}: {all:?}");
        all[2..].to_vec()
    }

    #[test]
    fn gpio40_toggles_every_10_ms() {
        // C1 (R1): edges on GPIO40 every 10 ms +- 1 us, levels alternate, the
        // first periodic edge rises.
        let (events, stderr) = bank1_run();
        let gpio40 = periodic(&events, "GPIO40");
        assert!(gpio40.len() >= 8, "{gpio40:?}");
        assert_eq!(gpio40[0].1, 1, "first periodic edge rising: {gpio40:?}");
        for pair in gpio40.windows(2) {
            let gap = pair[1].0 - pair[0].0;
            assert!(gap.abs_diff(PERIOD) <= US, "gap {gap} ps: {gpio40:?}");
            assert_ne!(pair[0].1, pair[1].1, "levels alternate: {gpio40:?}");
        }
        // C3 (R3): the firmware set GPIO22 (not on the ESP32-S3) in GPIO_ENABLE
        // and GPIO_OUT: no event, no error, no warning.
        assert_eq!(stderr, "");
        assert!(edges(&events, "GPIO22").is_empty());
    }

    #[test]
    fn gpio36_and_gpio48_follow_the_timer() {
        // C2 (R1): GPIO36 with GPIO40, GPIO48 the opposite way, each written
        // right after GPIO40 (well under 1 ms later).
        let (events, _) = bank1_run();
        let gpio40 = periodic(&events, "GPIO40");
        let gpio36 = periodic(&events, "GPIO36");
        assert_eq!(gpio36.len(), gpio40.len(), "{gpio36:?} {gpio40:?}");
        for ((t36, l36), (t40, l40)) in gpio36.iter().zip(&gpio40) {
            assert_eq!(l36, l40);
            assert!(*t36 > *t40 && t36 - t40 < MS, "GPIO36 {t36}, GPIO40 {t40}");
        }
        // GPIO48 starts low after the register check and goes high at the
        // second timer edge (GPIO40 falls).
        let gpio48 = periodic(&events, "GPIO48");
        assert_eq!(gpio48[0].1, 1, "{gpio48:?}");
        for ((t48, l48), (t40, l40)) in gpio48.iter().zip(&gpio40[1..]) {
            assert_eq!(*l48, 1 - l40);
            assert!(*t48 > *t40 && t48 - t40 < MS, "GPIO48 {t48}, GPIO40 {t40}");
        }
    }

    #[test]
    fn bank1_registers_read_back_after_w1ts_and_w1tc() {
        // C4 (R2): the values the firmware read are printed on UART0; the
        // register writes gave one high and one low edge per pin, in order.
        let (events, _) = bank1_run();
        assert!(text(&events).contains(REGISTERS), "{:?}", text(&events));
        let check = |pin: &str| {
            let all = edges(&events, pin);
            assert_eq!(
                all.iter().take(2).map(|(_, l)| *l).collect::<Vec<_>>(),
                [1, 0],
                "{pin}: {all:?}"
            );
            (all[0].0, all[1].0)
        };
        let (set36, clear36) = check("GPIO36");
        let (set40, clear40) = check("GPIO40");
        let (set48, clear48) = check("GPIO48");
        // One W1TS write sets all three; W1TC clears GPIO40 first, the write of
        // GPIO_OUT1 clears GPIO36 and GPIO48 together.
        assert_eq!((set36, set40), (set48, set48));
        assert!(clear40 > set40 && clear36 > clear40, "{clear40} {clear36}");
        assert_eq!(clear36, clear48);
    }

    #[test]
    fn bank1_runs_are_identical() {
        let (first, _) = bank1_run();
        let (second, _) = bank1_run();
        assert!(!edges(&first, "GPIO40").is_empty());
        assert_eq!(first, second);
    }

    #[test]
    fn en_low_while_gpio40_high_reports_it_low() {
        // C5 (R4): in 1 ms steps until GPIO40 is high from the timer, EN low
        // 1 ms later (GPIO40 still high): GPIO40 and GPIO36 low at the EN edge,
        // then quiet. GPIO48 is low at that time and gives no edge.
        let (child, mut client) = serve();
        let mut events = Vec::new();
        while !periodic_high(&events) {
            assert!(client.accepted_time() < 200 * MS, "{events:?}");
            let end = client.accepted_time() + MS;
            run(&mut client, end, MS, &mut events);
        }
        let off = client.accepted_time() + MS;
        client.send(&Message::Edge {
            t: off,
            pin: "EN".to_string(),
            level: 0,
        });
        let before = events.len();
        run(&mut client, off + 5 * PERIOD, 20 * MS, &mut events);
        let stderr = close(client, child);
        let after = &events[before..];
        assert_eq!(edges(after, "GPIO40"), [(off, 0)], "{after:?}");
        assert_eq!(edges(after, "GPIO36"), [(off, 0)], "{after:?}");
        assert_eq!(edges(after, "GPIO48"), [], "{after:?}");
        assert_eq!(stderr, "");
    }

    /// GPIO40 went high from the timer (third edge or later, level 1).
    fn periodic_high(events: &[Message]) -> bool {
        let all = edges(events, "GPIO40");
        all.len() > 2 && all.last().is_some_and(|(_, level)| *level == 1)
    }
}
