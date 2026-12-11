// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! emu#040 on the `esp32s3` target: UART pins through the GPIO matrix.
//! Module of `esp32.rs` (CI job `emulators`). Firmware
//! `examples/esp32s3/uart_route`: UART1 on TX GPIO3 / RX GPIO46, UART0 TX
//! on GPIO5, then an echo on UART1 with the commands `m` (TX to GPIO4), `d`
//! (TX also on GPIO6) and `r` (RX back to GPIO18).

mod speed_medium {
    use std::process::Child;

    use crate::client::Client;
    use crate::common::{finish, read_listening, spawn_in};
    use mspice_emu_bridge::protocol::{Encoding, Message, Uart};

    const MS: u64 = 1_000_000_000;
    const CHUNK: u64 = 20 * MS;
    const FIRMWARE: &str = "downloads/examples/esp32s3/uart_route.bin";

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
                ("GPIO3", "out"),
                ("GPIO4", "out"),
                ("GPIO5", "out"),
                ("GPIO6", "out"),
                ("GPIO43", "out"),
                ("GPIO46", "in"),
                ("GPIO18", "in"),
            ],
        );
        (child, client)
    }

    /// UART bytes `(t, pin, byte)` of `events`.
    fn bytes(events: &[Message]) -> Vec<(u64, String, u8)> {
        events
            .iter()
            .filter_map(|message| match message {
                Message::Uart(uart) => Some(
                    uart.data
                        .iter()
                        .map(|byte| (uart.t, uart.pin.clone(), *byte))
                        .collect::<Vec<_>>(),
                ),
                _ => None,
            })
            .flatten()
            .collect()
    }

    /// The bytes on `pin`, as text.
    fn on(events: &[Message], pin: &str) -> String {
        bytes(events)
            .into_iter()
            .filter(|(_, p, _)| p == pin)
            .map(|(_, _, byte)| char::from(byte))
            .collect()
    }

    struct Session {
        client: Client,
        child: Child,
        events: Vec<Message>,
    }

    impl Session {
        /// `data` on `pin` 1 ms after the accepted time.
        fn send(&mut self, pin: &str, data: &[u8]) {
            let t = self.client.accepted_time() + MS;
            self.client.send(&Message::Uart(Uart {
                t,
                pin: pin.to_string(),
                baud: 115_200,
                format: "8N1".to_string(),
                data: data.to_vec(),
            }));
        }

        /// Runs until `byte` went out on `pin` (at most 200 ms more).
        fn until(&mut self, pin: &str, byte: u8) {
            let limit = self.client.accepted_time() + 200 * MS;
            while !bytes(&self.events)
                .iter()
                .any(|(_, p, b)| p == pin && *b == byte)
            {
                assert!(
                    self.client.accepted_time() < limit,
                    "no {:?} on {pin}: {:?}",
                    char::from(byte),
                    bytes(&self.events)
                );
                let until = self.client.accepted_time() + CHUNK;
                for message in self.client.advance(until).unwrap() {
                    if !matches!(message, Message::Stopped { .. }) {
                        self.events.push(message);
                    }
                }
            }
        }

        fn run_for(&mut self, time: u64) {
            let end = self.client.accepted_time() + time;
            while self.client.accepted_time() < end {
                for message in self.client.advance(end).unwrap() {
                    if !matches!(message, Message::Stopped { .. }) {
                        self.events.push(message);
                    }
                }
            }
        }

        fn close(mut self) -> (Vec<Message>, String) {
            self.client.bye();
            let (code, _, stderr) = finish(self.child);
            assert_eq!(code, Some(0), "{stderr}");
            (self.events, stderr)
        }
    }

    /// The whole command sequence; events and stderr.
    fn route_run() -> (Vec<Message>, String) {
        let (child, client) = serve();
        let mut s = Session {
            client,
            child,
            events: Vec::new(),
        };
        s.until("GPIO3", b'>');
        // R2: GPIO46 reaches UART1; R4: GPIO18 (default RX) no longer.
        s.send("GPIO46", b"ab");
        s.send("GPIO18", b"x");
        s.until("GPIO3", b'b');
        // R3: TX moves to GPIO4 from the next byte (the echo of 'm').
        s.send("GPIO46", b"m");
        s.until("GPIO4", b'm');
        // TX on two pins.
        s.send("GPIO46", b"d");
        s.until("GPIO6", b'd');
        // RX back to GPIO18: GPIO46 is not heard any more (R4).
        s.send("GPIO46", b"r");
        s.until("GPIO6", b'r');
        s.send("GPIO46", b"c");
        s.send("GPIO18", b"e");
        s.until("GPIO6", b'e');
        s.run_for(5 * MS);
        s.close()
    }

    #[test]
    fn uart_pins_follow_the_gpio_matrix() {
        let (events, stderr) = route_run();
        // R1: UART1 on GPIO3 until 'm', then GPIO4, from 'd' also GPIO6;
        // UART0 moved to GPIO5. GPIO17 (default UART1 TX, not mapped)
        // stays quiet, else EMU014 would be in stderr.
        assert_eq!(on(&events, "GPIO3"), "<>ab");
        assert_eq!(on(&events, "GPIO5"), "0");
        assert_eq!(on(&events, "GPIO4"), "mdre");
        assert_eq!(on(&events, "GPIO6"), "dre");
        // Both pins of one byte at the same time.
        let at = |pin: &str, byte: u8| {
            bytes(&events)
                .into_iter()
                .find(|(_, p, b)| p == pin && *b == byte)
                .unwrap()
                .0
        };
        for byte in *b"dre" {
            assert_eq!(at("GPIO4", byte), at("GPIO6", byte));
        }
        // The ROM banner stays on GPIO43, nothing of the app follows it.
        assert!(on(&events, "GPIO43").starts_with("ESP-ROM:"), "{events:?}");
        assert!(at("GPIO43", b'\n') < at("GPIO3", b'<'));
        // R4: 'x' (GPIO18 while RX is on GPIO46) and 'c' (GPIO46 after the
        // move back) reach no UART: no echo, EMU013 once per pin.
        assert_eq!(
            stderr,
            "warning EMU013: UART RX bytes on GPIO18 dropped, no UART listens on this pin\n\
             warning EMU013: UART RX bytes on GPIO46 dropped, no UART listens on this pin\n"
        );
    }

    #[test]
    fn uart_route_runs_are_identical() {
        let (first, _) = route_run();
        let (second, _) = route_run();
        assert_eq!(first, second);
    }
}
