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

/// `upload` and `serve --serial` errors without QEMU.
mod arguments {
    use crate::common::{finish, spawn_in};

    fn mspice_emu(args: &[&str]) -> (Option<i32>, String, String) {
        finish(spawn_in(&super::speed_medium_root(), args))
    }

    #[test]
    fn unreadable_image_is_emu054() {
        let (code, _, stderr) =
            mspice_emu(&["upload", "no-such-image.bin", "--port", "tcp:127.0.0.1:9"]);
        assert_eq!(code, Some(1));
        assert_eq!(
            stderr,
            "error EMU054: cannot read image 'no-such-image.bin'\n"
        );
    }

    #[test]
    fn closed_port_is_emu055() {
        // A port nobody listens on: bind, read the number, close.
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let (code, _, stderr) = mspice_emu(&[
            "upload",
            "Cargo.toml",
            "--port",
            &format!("tcp:127.0.0.1:{port}"),
        ]);
        assert_eq!(code, Some(1));
        assert!(
            stderr.starts_with(&format!(
                "error EMU055: serial port: cannot connect to 'tcp:127.0.0.1:{port}': "
            )),
            "{stderr}"
        );
    }

    #[test]
    fn bad_upload_arguments_are_emu006() {
        let cases: [(&[&str], &str); 5] = [
            (
                &["upload", "--port", "tcp:127.0.0.1:9"],
                "missing image file",
            ),
            (&["upload", "a.bin"], "missing option '--port'"),
            (
                &[
                    "upload",
                    "a.bin",
                    "--port",
                    "tcp:127.0.0.1:9",
                    "--baud",
                    "300",
                ],
                "invalid value '300' for '--baud'; expected 1200 to 5000000",
            ),
            (
                &["upload", "a.bin", "--port", "unix:/x"],
                "invalid port 'unix:/x'; expected tcp:<loopback ip>:<port>",
            ),
            (&["upload", "a.bin", "b.bin"], "unexpected argument 'b.bin'"),
        ];
        for (args, reason) in cases {
            let (code, _, stderr) = mspice_emu(args);
            assert_eq!(code, Some(2), "{args:?}");
            assert_eq!(
                stderr,
                format!("error EMU006: {reason}; see 'mspice-emu --help'\n"),
                "{args:?}"
            );
        }
    }

    #[test]
    fn serial_is_for_esp32s3_only() {
        let (code, _, stderr) = mspice_emu(&[
            "serve",
            "--target",
            "scripted",
            "--serial",
            "tcp:127.0.0.1:0",
        ]);
        assert_eq!(code, Some(2));
        assert_eq!(
            stderr,
            "error EMU006: '--serial' is for target esp32s3, not 'scripted'; see 'mspice-emu --help'\n"
        );
        let (code, _, stderr) = mspice_emu(&[
            "serve",
            "--target",
            "esp32s3",
            "--firmware",
            "x.bin",
            "--serial",
            "tcp:10.0.0.1:5",
        ]);
        assert_eq!(code, Some(2));
        assert_eq!(
            stderr,
            "error EMU006: invalid serial address 'tcp:10.0.0.1:5'; expected tcp:<loopback ip>:<port>\n"
        );
    }
}

fn speed_medium_root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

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

/// R2 to R5: `serve --serial` and `mspice-emu upload` with a test engine
/// that models the board's two-transistor auto-reset circuit.
mod speed_medium_upload {
    use std::io::Read;
    use std::process::{Child, ChildStdout};
    use std::time::{Duration, Instant};

    use crate::client::{Client, Got, STEP};
    use crate::common::{finish, spawn_in};
    use mspice_emu_bridge::protocol::{Encoding, Message, Uart};

    const MS: u64 = 1_000_000_000;
    const US: u64 = 1_000_000;
    /// EN with 10 kOhm / 1 uF crosses V_IH (0.75 VDD) after 1.386 tau.
    const EN_RC: u64 = 13_863 * US;
    const FLASH_BOOT: &str = "boot:0x8 (SPI_FAST_FLASH_BOOT)";

    fn line(stdout: &mut ChildStdout) -> String {
        // Byte by byte: a buffered reader would swallow the next lines.
        let mut bytes = Vec::new();
        let mut byte = [0u8];
        while stdout.read(&mut byte).unwrap() == 1 && byte[0] != b'\n' {
            bytes.push(byte[0]);
        }
        String::from_utf8(bytes).unwrap()
    }

    /// `serve` of `firmware` with the USB-UART bridge; the engine maps
    /// UART0 TX, DTR, RTS, EN, GPIO0.
    fn serve(firmware: &str) -> (Child, Client, String) {
        serve_with(firmware, &[])
    }

    /// [`serve`] with the pins `extra` mapped as well.
    fn serve_with(firmware: &str, extra: &[(&str, &str)]) -> (Child, Client, String) {
        let firmware = format!("downloads/examples/esp32s3/{firmware}.bin");
        let mut child = spawn_in(
            &super::speed_medium_root(),
            &[
                "serve",
                "--target",
                "esp32s3",
                "--firmware",
                &firmware,
                "--encoding",
                "json",
                "--serial",
                "tcp:127.0.0.1:0",
            ],
        );
        let stdout = child.stdout.as_mut().unwrap();
        let serial = line(stdout);
        let Some(serial) = serial.strip_prefix("serial port on ").map(str::to_string) else {
            let (code, _, stderr) = finish(child);
            panic!("serve did not start (exit {code:?}): {serial} {stderr}");
        };
        let listening = line(stdout);
        let spec = listening.strip_prefix("listening on ").unwrap().to_string();
        let mut client = Client::connect(&spec, Encoding::Json);
        client.hello_with(&["uart"]);
        let mut pins = vec![
            ("GPIO43", "out"),
            ("DTR", "out"),
            ("RTS", "out"),
            ("EN", "in"),
            ("GPIO0", "in"),
        ];
        pins.extend_from_slice(extra);
        client.pinmap_modes("esp32s3", &pins);
        (child, client, serial)
    }

    /// `mspice-emu upload`; returns after its first line (request sent).
    fn upload(image: &str, serial: &str, baud: &str) -> Child {
        let mut child = spawn_in(
            &super::speed_medium_root(),
            &["upload", image, "--port", serial, "--baud", baud],
        );
        let first = line(child.stdout.as_mut().unwrap());
        assert!(first.starts_with("connected to "), "{first}");
        child
    }

    /// Engine side of the board: DTR/RTS of the bridge drive EN and GPIO0
    /// through Q1/Q2; EN rises after `en_delay` (RC), falls at once.
    struct Board {
        client: Client,
        /// The `serve` process.
        child: Option<Child>,
        t_acc: u64,
        en_delay: u64,
        dtr: u8,
        rts: u8,
        en_low: bool,
        /// Inputs not yet reached. Sent before each `advance` whose
        /// horizon contains them (DRAFT.md section 7: not after `until`;
        /// dropped by the endpoint after an early stop before them).
        /// Last field: sent with the current `advance`.
        pending: Vec<(u64, &'static str, u8, bool)>,
        events: Vec<Message>,
    }

    impl Board {
        fn new(client: Client, child: Child, en_delay: u64) -> Self {
            Self {
                client,
                child: Some(child),
                t_acc: 0,
                en_delay,
                dtr: 1,
                rts: 1,
                en_low: false,
                pending: Vec::new(),
                events: Vec::new(),
            }
        }

        fn input(&mut self, t: u64, pin: &'static str, level: u8) {
            self.pending.push((t, pin, level, false));
        }

        fn circuit(&mut self, t: u64, pin: &str, level: u8) {
            let gpio0_before = u8::from(!(self.dtr == 0 && self.rts == 1));
            if pin == "DTR" {
                self.dtr = level;
            } else {
                self.rts = level;
            }
            let gpio0 = u8::from(!(self.dtr == 0 && self.rts == 1));
            if gpio0 != gpio0_before {
                self.input(t, "GPIO0", gpio0);
            }
            let pulled = self.dtr == 1 && self.rts == 0;
            if pulled && !self.en_low {
                self.en_low = true;
                self.pending.retain(|(_, pin, _, _)| *pin != "EN");
                self.input(t, "EN", 0);
            } else if !pulled && self.en_low {
                self.en_low = false;
                self.input(t + self.en_delay, "EN", 1);
            }
        }

        /// One `advance` (no 100 ms quiet check: thousands of them).
        fn advance(&mut self, until: u64) {
            if !self.try_advance(until) {
                let (code, _, stderr) = finish(self.child.take().unwrap());
                let text = self.text(0, u64::MAX);
                let tail: String = text
                    .chars()
                    .rev()
                    .take(1500)
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .collect();
                panic!(
                    "endpoint closed at {} ps (exit {code:?}): {stderr}UART0 tail: {tail:?}",
                    self.t_acc
                );
            }
        }

        fn try_advance(&mut self, until: u64) -> bool {
            for (t, pin, level, sent) in &mut self.pending {
                if *t <= until {
                    *sent = true;
                    self.client.send(&Message::Edge {
                        t: *t,
                        pin: (*pin).to_string(),
                        level: *level,
                    });
                }
            }
            self.client.send(&Message::Advance { until });
            loop {
                let message = match self.client.recv(STEP) {
                    Got::Message(message) => message,
                    Got::Closed => return false,
                    other => panic!("no 'stopped': {other:?}"),
                };
                match message {
                    Message::Stopped { at, .. } => {
                        self.t_acc = at;
                        // Applied: sent and reached. Sent after `at`:
                        // dropped by the endpoint, sent again. New ones
                        // (from edges of this advance) stay.
                        self.pending.retain(|(t, _, _, sent)| !(*sent && *t <= at));
                        for (_, _, _, sent) in &mut self.pending {
                            *sent = false;
                        }
                        return true;
                    }
                    Message::Edge { t, ref pin, level } if pin == "DTR" || pin == "RTS" => {
                        let pin = pin.clone();
                        self.events.push(message);
                        self.circuit(t, &pin, level);
                    }
                    other => self.events.push(other),
                }
            }
        }

        /// Runs until `uploader` exits (at most to `limit`), then `after`
        /// more. Returns the exit code, stdout, stderr of the uploader and
        /// the time it ended.
        fn run(
            &mut self,
            uploader: Child,
            limit: u64,
            after: u64,
        ) -> ((Option<i32>, String, String), u64) {
            let mut uploader = uploader;
            let wall = Instant::now() + Duration::from_secs(600);
            while uploader.try_wait().unwrap().is_none() {
                assert!(self.t_acc < limit, "upload did not end by {limit} ps");
                assert!(Instant::now() < wall, "upload too slow");
                self.advance(self.t_acc + 5 * MS);
            }
            let end = self.t_acc;
            while self.t_acc < end + after {
                self.advance((self.t_acc + 5 * MS).min(end + after));
            }
            (finish(uploader), end)
        }

        fn text(&self, from: u64, to: u64) -> String {
            let bytes: Vec<u8> = self
                .events
                .iter()
                .filter_map(|message| match message {
                    Message::Uart(uart) if uart.t >= from && uart.t < to => Some(uart.data.clone()),
                    _ => None,
                })
                .flatten()
                .collect();
            String::from_utf8_lossy(&bytes).into_owned()
        }

        fn close(mut self) {
            self.client.bye();
            let (code, _, stderr) = finish(self.child.take().unwrap());
            assert_eq!(code, Some(0), "{stderr}");
        }
    }

    /// `uart_echo` without the erased rest of the flash (as an app image
    /// of `idf.py` is shorter than the flash), in a temporary file.
    fn short_image(name: &str) -> String {
        short_image_of("uart_echo", name)
    }

    /// [`short_image`] of the example `firmware`.
    fn short_image_of(firmware: &str, name: &str) -> String {
        let image = std::fs::read(
            super::speed_medium_root().join(format!("downloads/examples/esp32s3/{firmware}.bin")),
        )
        .unwrap();
        let used = image.iter().rposition(|byte| *byte != 0xFF).unwrap() + 1;
        let path = std::env::temp_dir().join(format!(
            "mspice-emu-upload-{}-{name}.bin",
            std::process::id()
        ));
        std::fs::write(&path, &image[..used.next_multiple_of(4096)]).unwrap();
        path.display().to_string()
    }

    #[test]
    fn upload_through_the_auto_reset_circuit_boots_the_new_image() {
        // R2, R3, R4, R5 (with EN capacitor): blink runs, the upload resets
        // into download mode, writes uart_echo, resets; uart_echo starts
        // ('<' and '>') in the same run.
        let image = short_image("ok");
        let (child, client, serial) = serve("blink");
        let uploader = upload(&image, &serial, "921600");
        let mut board = Board::new(client, child, EN_RC);
        let ((code, stdout, stderr), end) = board.run(uploader, 30_000 * MS, 300 * MS);
        assert_eq!((code, stderr.as_str()), (Some(0), ""), "{stdout}");
        let steps: Vec<&str> = stdout
            .lines()
            .map(|line| line.split_once(" ms ").map_or(line, |(_, step)| step))
            .collect();
        assert_eq!(
            steps[..4],
            [
                "reset into download mode",
                "sync",
                "change baud rate to 921600",
                "attach flash"
            ]
        );
        assert!(steps[4].starts_with("erase and write "), "{stdout}");
        assert_eq!(steps[5..], ["verify", "hard reset", "done"], "{stdout}");
        // The reset starts at 1 ms, before blink's ROM banner: the first
        // banner is the download mode.
        let download = board.text(0, 300 * MS);
        assert!(
            download.contains("boot:0x0 (DOWNLOAD(USB/UART0))\r\nwaiting for download"),
            "{download:?}"
        );
        let after = board.text(end - 100 * MS, end + 300 * MS);
        assert!(after.contains(FLASH_BOOT), "{after:?}");
        assert!(after.ends_with("<>"), "{after:?}");
        board.close();
        std::fs::remove_file(image).unwrap();
    }

    #[test]
    fn upload_after_the_firmware_ran_boots_the_new_image() {
        // emu#039 R1, eval C1: blink runs 60 ms (its app runs from the flash
        // cache) before the upload, as in a board simulation. After the hard
        // reset uart_echo boots in the same run and echoes `abc`; no EMU010.
        // Before emu#039 QEMU kept blink's translated code of the flash
        // pages and uart_echo ended in a panic loop.
        let image = short_image("late");
        let (child, client, serial) = serve_with("blink", &[("GPIO44", "in")]);
        let mut board = Board::new(client, child, EN_RC);
        while board.t_acc < 60 * MS {
            board.advance(board.t_acc + 5 * MS);
        }
        let before = board.text(0, 60 * MS);
        assert!(before.contains(FLASH_BOOT), "{before:?}");
        let uploader = upload(&image, &serial, "921600");
        let ((code, stdout, stderr), end) = board.run(uploader, 30_000 * MS, 300 * MS);
        assert_eq!((code, stderr.as_str()), (Some(0), ""), "{stdout}");
        assert!(stdout.ends_with(" ms done\n"), "{stdout}");
        let after = board.text(end - 100 * MS, u64::MAX);
        assert!(after.contains(FLASH_BOOT), "{after:?}");
        assert!(after.ends_with("<>"), "{after:?}");
        // The engine sends `abc` to UART0 RX, uart_echo sends it back.
        let start = board.t_acc + MS;
        board.client.send(&Message::Uart(Uart {
            t: start,
            pin: "GPIO44".to_string(),
            baud: 115_200,
            format: "8N1".to_string(),
            data: b"abc".to_vec(),
        }));
        while board.t_acc < start + 10 * MS {
            board.advance(board.t_acc + 5 * MS);
        }
        assert_eq!(board.text(start, u64::MAX), "abc");
        board.close();
        std::fs::remove_file(image).unwrap();
    }

    #[test]
    fn panic_of_the_uploaded_firmware_is_emu010() {
        // emu#039 R2, eval C3: a guest reset during the run still ends QEMU
        // (-no-reboot), also for a firmware booted after an upload.
        let image = short_image_of("panic", "panic");
        let (child, client, serial) = serve("blink");
        let mut board = Board::new(client, child, EN_RC);
        while board.t_acc < 60 * MS {
            board.advance(board.t_acc + 5 * MS);
        }
        let uploader = upload(&image, &serial, "921600");
        let mut uploader = uploader;
        while uploader.try_wait().unwrap().is_none() {
            assert!(board.t_acc < 30_000 * MS, "upload did not end");
            board.advance(board.t_acc + 5 * MS);
        }
        let (code, stdout, stderr) = finish(uploader);
        assert_eq!((code, stderr.as_str()), (Some(0), ""), "{stdout}");
        let end = board.t_acc;
        let mut closed = false;
        while board.t_acc < end + 2_000 * MS {
            if !board.try_advance(board.t_acc + 5 * MS) {
                closed = true;
                break;
            }
        }
        assert!(closed, "endpoint must close after the panic");
        let after = board.text(end - 100 * MS, u64::MAX);
        assert!(after.contains(FLASH_BOOT), "{after:?}");
        let (code, _, stderr) = finish(board.child.take().unwrap());
        assert_eq!(code, Some(1), "{stderr}");
        assert!(
            stderr.ends_with(
                "error EMU010: 'downloads/esp32/qemu/bin/qemu-system-xtensa' exited with code 0 \
                 during the run\n"
            ),
            "{stderr}"
        );
        std::fs::remove_file(image).unwrap();
    }

    #[test]
    fn without_en_capacitor_the_upload_names_the_failed_step() {
        // R5 (negative): EN follows the transistors at once. DTR and RTS
        // change one after the other, so EN rises while GPIO0 is still
        // high: the ROM boots the flash and never answers SYNC.
        let image = short_image("nocap");
        let (child, client, serial) = serve("blink");
        let uploader = upload(&image, &serial, "115200");
        let mut board = Board::new(client, child, 0);
        let ((code, stdout, stderr), _) = board.run(uploader, 5_000 * MS, MS);
        assert_eq!(code, Some(1), "{stdout}");
        assert_eq!(
            stderr,
            "error EMU051: no sync from ROM bootloader within 1000 ms\n"
        );
        assert!(
            stdout.trim_end().ends_with(
                "failed step 'reset into download mode': ROM reports boot:0x8 \
                 (SPI_FAST_FLASH_BOOT), not download mode; GPIO0 must be low at the rising \
                 edge of EN"
            ),
            "{stdout}"
        );
        board.close();
        std::fs::remove_file(image).unwrap();
    }

    #[test]
    fn image_larger_than_the_flash_is_emu052() {
        let path =
            std::env::temp_dir().join(format!("mspice-emu-upload-{}-big.bin", std::process::id()));
        std::fs::write(&path, vec![0u8; (4 << 20) + 1]).unwrap();
        let (child, client, serial) = serve("blink");
        let uploader = upload(&path.display().to_string(), &serial, "115200");
        let mut board = Board::new(client, child, EN_RC);
        let ((code, _, stderr), end) = board.run(uploader, 100 * MS, MS);
        assert_eq!(code, Some(1));
        assert_eq!(
            stderr,
            "error EMU052: image 4194305 bytes larger than flash 4194304 bytes\n"
        );
        // Nothing happened on the board.
        assert!(end <= 10 * MS, "{end}");
        assert!(
            !board
                .events
                .iter()
                .any(|event| matches!(event, Message::Edge { .. }))
        );
        board.close();
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn end_of_simulation_during_the_upload_is_emu053() {
        let image = short_image("cut");
        let (child, client, serial) = serve("blink");
        let mut uploader = upload(&image, &serial, "115200");
        let mut board = Board::new(client, child, EN_RC);
        while board.t_acc < 400 * MS {
            board.advance(board.t_acc + 5 * MS);
        }
        assert!(uploader.try_wait().unwrap().is_none());
        board.close();
        let (code, _, stderr) = finish(uploader);
        assert_eq!(code, Some(1));
        assert_eq!(
            stderr,
            "error EMU053: ROM bootloader, step 'write flash': the simulation ended\n"
        );
        std::fs::remove_file(image).unwrap();
    }
}
