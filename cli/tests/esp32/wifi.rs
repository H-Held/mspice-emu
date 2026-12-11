// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! Wi-Fi (emu#025) through `mspice-emu serve --radio`: the example
//! `examples/esp32s3-wifi-http/` (esp_wifi shim of
//! `examples/components/esp_wifi/`) built for ESP32-S3 and ESP32 joins the
//! simulated access point, gets an address by DHCP and fetches a page from
//! a test server on the host. Module of `esp32.rs`, so the CI job
//! `emulators` runs its `speed_medium` tests.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::Child;

use super::client::Client;
use super::common::{finish, spawn_in};
use super::{root, temp_dir};
use mspice_emu_bridge::protocol::{Encoding, Message};

const MS: u64 = 1_000_000_000;
const S: u64 = 1_000 * MS;
/// Port of the page in the example (`http://192.168.4.1:18080/hello`).
const PORT: u16 = 18080;
const BODY: &str = "hello from the host";

// ---------------------------------------------------------------- fast

#[test]
fn radio_option_errors() {
    // R2: `--radio` reads the co-simulation file before QEMU starts.
    let dir = temp_dir("esp32-radio");
    std::fs::write(dir.join("bad.toml"), "[[radio.ap]]\nssid = \"x\"\n").unwrap();
    let cases = [
        (
            vec!["--radio", "bad.toml"],
            "error EMU064: radio config line 1: [[radio.ap]] needs 'channel'\n",
        ),
        (
            vec!["--radio-node", "board"],
            "error EMU072: '--radio-node' needs '--radio <file>'\n",
        ),
    ];
    for (options, stderr) in cases {
        let mut args = vec![
            "serve",
            "--target",
            "esp32s3",
            "--firmware",
            "wifi_http.bin",
        ];
        args.extend(options);
        let (code, _, text) = finish(spawn_in(&dir, &args));
        assert_eq!((code, text.as_str()), (Some(1), stderr));
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

// ---------------------------------------------------------------- medium

mod speed_medium {
    use super::*;

    fn firmware(chip: &str) -> String {
        format!("downloads/examples/{chip}/wifi_http.bin")
    }

    /// Request lines seen by the test server.
    static REQUESTS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

    /// Starts once (tests run in parallel) a server on `PORT` that answers
    /// every connection with `BODY`.
    fn http_server() {
        static STARTED: std::sync::Once = std::sync::Once::new();
        STARTED.call_once(|| {
            let listener = TcpListener::bind(("127.0.0.1", PORT))
                .unwrap_or_else(|error| panic!("test needs port {PORT} free: {error}"));
            std::thread::spawn(move || {
                for stream in listener.incoming() {
                    let Ok(mut stream) = stream else { return };
                    let mut request = Vec::new();
                    let mut buf = [0; 512];
                    while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                        match stream.read(&mut buf) {
                            Ok(0) | Err(_) => break,
                            Ok(n) => request.extend(&buf[..n]),
                        }
                    }
                    let text = String::from_utf8_lossy(&request);
                    let line = text.lines().next().unwrap_or("").to_string();
                    REQUESTS.lock().unwrap().push(line);
                    let _ = write!(
                        stream,
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{BODY}",
                        BODY.len()
                    );
                }
            });
        });
    }

    /// Co-simulation file: the example's, with `psk` and the access point
    /// at `distance` m (no wall).
    fn cosim(name: &str, psk: &str, distance: f64) -> PathBuf {
        let dir = temp_dir(name);
        let path = dir.join("cosim.toml");
        std::fs::write(
            &path,
            format!(
                "[[radio.node]]\nid = \"board\"\nposition = [{distance}, 0, 1]\n\
                 [[radio.ap]]\nssid = \"mspice-lab\"\npsk = \"{psk}\"\nchannel = 6\n\
                 position = [0, 0, 1]\nbridge = \"nat\"\n"
            ),
        )
        .unwrap();
        path
    }

    fn serve(chip: &str, radio: &str) -> (Child, Client) {
        let mut child = spawn_in(
            &root(),
            &[
                "serve",
                "--target",
                chip,
                "--firmware",
                &firmware(chip),
                "--radio",
                radio,
                "--encoding",
                "json",
            ],
        );
        let Ok(spec) = super::super::common::read_listening(&mut child) else {
            let (code, _, stderr) = finish(child);
            panic!("serve did not start (exit {code:?}): {stderr}");
        };
        let mut client = Client::connect(&spec, Encoding::Json);
        client.hello_with(&["uart"]);
        let tx = if chip == "esp32" { "GPIO1" } else { "GPIO43" };
        client.pinmap_modes(chip, &[(tx, "out")]);
        (child, client)
    }

    /// UART0 text from the first "wifi:" on, until `done` is in it and a
    /// line ends, or `end` ps; (text, time of the stop).
    fn run_until(client: &mut Client, done: &str, end: u64) -> (String, Option<u64>) {
        let mut t_acc = 0;
        let mut text = String::new();
        while t_acc < end {
            for message in client.advance((t_acc + 200 * MS).min(end)).unwrap() {
                match message {
                    Message::Stopped { at, .. } => t_acc = at,
                    Message::Uart(uart) => text.push_str(&String::from_utf8_lossy(&uart.data)),
                    _ => {}
                }
            }
            if text.contains(done) && text.ends_with("\r\n") {
                let from = text.find("wifi:").unwrap_or(0);
                return (text[from..].to_string(), Some(t_acc));
            }
        }
        let from = text.find("wifi:").unwrap_or(0);
        (text[from..].to_string(), None)
    }

    fn close(mut client: Client, child: Child) -> String {
        client.bye();
        let (code, _, stderr) = finish(child);
        assert_eq!(code, Some(0), "{stderr}");
        stderr
    }

    /// R4 for `chip`: join, DHCP, GET from the host, body on UART0.
    fn fetches_the_page(chip: &str) {
        http_server();
        let radio = root().join("examples/esp32s3-wifi-http/cosim.toml");
        let (child, mut client) = serve(chip, radio.to_str().unwrap());
        let (text, at) = run_until(&mut client, "http: done", 10 * S);
        close(client, child);
        assert!(at.is_some(), "no page within 10 s: {text:?}");
        assert_eq!(
            text,
            format!(
                "wifi: started\nwifi: got ip 192.168.4.100\nhttp: status 200 length {}\n\
                 {BODY}\nhttp: done\n",
                BODY.len()
            )
            .replace('\n', "\r\n")
        );
        assert!(
            REQUESTS
                .lock()
                .unwrap()
                .contains(&"GET /hello HTTP/1.1".to_string())
        );
    }

    #[test]
    fn esp32s3_fetches_the_page_through_the_access_point() {
        fetches_the_page("esp32s3");
    }

    #[test]
    fn esp32_fetches_the_page_through_the_access_point() {
        fetches_the_page("esp32");
    }

    #[test]
    fn wrong_psk_is_reason_15_without_emulator_error() {
        let radio = cosim("wifi-psk", "another-psk", 5.0);
        let (child, mut client) = serve("esp32s3", radio.to_str().unwrap());
        let (text, at) = run_until(&mut client, "wifi: disconnected", 10 * S);
        let stderr = close(client, child);
        assert!(at.is_some(), "{text:?}");
        assert_eq!(text, "wifi: started\r\nwifi: disconnected 15\r\n");
        assert_eq!(stderr, "");
        std::fs::remove_dir_all(radio.parent().unwrap()).unwrap();
    }

    #[test]
    fn out_of_range_is_reason_201() {
        let radio = cosim("wifi-far", "emulated-psk", 5000.0);
        let (child, mut client) = serve("esp32s3", radio.to_str().unwrap());
        let (text, at) = run_until(&mut client, "wifi: disconnected", 10 * S);
        close(client, child);
        assert!(at.is_some(), "{text:?}");
        assert_eq!(text, "wifi: started\r\nwifi: disconnected 201\r\n");
        std::fs::remove_dir_all(radio.parent().unwrap()).unwrap();
    }
}
