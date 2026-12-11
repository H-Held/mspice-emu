// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! emu#018 R2: the unpacked Linux package runs the blink example of every
//! target from a folder without the repository, without network and without
//! a fetch script. Needs `MSPICE_EMU_PACKAGE_DIR=<unpacked package folder>`
//! (CI package job, fresh Ubuntu 22.04 container), and for `esp32s3`
//! `ESP32S3_ROM_PATH` (offline, R10). Run with `--ignored`.

#![cfg(target_os = "linux")]
// clippy.toml covers only test functions, not their helpers.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "../../bridge/tests/client/mod.rs"]
mod client;

mod common;

use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

use client::Client;
use common::finish;
use mspice_emu_bridge::protocol::{Encoding, Message};

const MS: u64 = 1_000_000_000;
const WHY: &str = "needs MSPICE_EMU_PACKAGE_DIR (unpacked package; CI package job)";

/// The unpacked package folder.
fn package() -> PathBuf {
    let dir = PathBuf::from(std::env::var_os("MSPICE_EMU_PACKAGE_DIR").expect(WHY));
    assert!(
        dir.join("manifest.json").is_file(),
        "{}: no manifest.json",
        dir.display()
    );
    dir
}

/// `serve` of the package program in an empty folder; connected client after
/// the handshake.
fn serve(tag: &str, args: &[&str]) -> (Child, Client, PathBuf) {
    let work = std::env::temp_dir().join(format!("mspice-emu-pkgrun-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).unwrap();
    let mut child = Command::new(package().join("mspice-emu"))
        .current_dir(&work)
        .args(["serve", "--encoding", "json"])
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let Ok(spec) = common::read_listening(&mut child) else {
        let (code, _, stderr) = finish(child);
        panic!("package serve {args:?} did not start (exit {code:?}): {stderr}");
    };
    let mut client = Client::connect(&spec, Encoding::Json);
    client.hello_with(&["sample", "uart"]);
    (child, client, work)
}

/// Edges of `pin` from `advance` steps of at most `step` up to `end`; ends
/// the session with `bye`.
fn edges(
    mut client: Client,
    child: Child,
    work: PathBuf,
    pin: &str,
    end: u64,
    step: u64,
) -> Vec<(u64, u8)> {
    let mut found = Vec::new();
    let mut t_acc = 0;
    while t_acc < end {
        for message in client
            .advance_answering((t_acc + step).min(end), &|_| 0.0)
            .unwrap()
        {
            match message {
                Message::Stopped { at, .. } => t_acc = at,
                Message::Edge { t, pin: p, level } if p == pin => found.push((t, level)),
                _ => {}
            }
        }
    }
    client.bye();
    let (code, _, stderr) = finish(child);
    assert_eq!(code, Some(0), "{stderr}");
    // Nothing was written into the working folder (R7).
    assert_eq!(std::fs::read_dir(&work).unwrap().count(), 0);
    std::fs::remove_dir_all(&work).unwrap();
    found
}

/// Edges `n x period` (n = 1, 2, ...) within `tolerance`, levels alternating
/// from 1.
fn assert_period(edges: &[(u64, u8)], first: u64, period: u64, tolerance: u64, count: usize) {
    assert!(edges.len() >= count, "{edges:?}");
    for (n, (t, level)) in edges.iter().enumerate() {
        let expected = first + n as u64 * period;
        assert!(
            t.abs_diff(expected) <= tolerance,
            "edge {n} at {t} ps, expected {expected}: {edges:?}"
        );
        assert_eq!(*level, u8::from(n % 2 == 0), "{edges:?}");
    }
}

#[test]
#[ignore = "needs MSPICE_EMU_PACKAGE_DIR (unpacked package; CI package job)"]
fn package_lists_every_target_available() {
    let out = Command::new(package().join("mspice-emu"))
        .current_dir(std::env::temp_dir())
        .arg("list-targets")
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    for id in [
        "scripted",
        "atmega328p",
        "esp32s3",
        "stm32f4",
        "stm32g0",
        "rtl_verilator",
    ] {
        let line = text
            .lines()
            .find(|l| l.starts_with(id))
            .unwrap_or_else(|| panic!("{id}: {text}"));
        assert!(line.ends_with(" available"), "{line}");
    }
}

#[test]
#[ignore = "needs MSPICE_EMU_PACKAGE_DIR (unpacked package; CI package job)"]
fn package_runs_avr_blink() {
    // As avr.rs C3: PB1 toggles every 500 ms.
    let firmware = package().join("examples/avr/blink.hex");
    let (child, mut client, work) = serve(
        "avr",
        &[
            "--target",
            "atmega328p",
            "--firmware",
            firmware.to_str().unwrap(),
        ],
    );
    client.pinmap_modes("atmega328p", &[("PB1", "out")]);
    let found = edges(client, child, work, "PB1", 2_100 * MS, 2_100 * MS);
    assert_period(&found, 500 * MS, 500 * MS, MS / 1000, 4);
}

#[test]
#[ignore = "needs MSPICE_EMU_PACKAGE_DIR and ESP32S3_ROM_PATH (CI package job)"]
fn package_runs_esp32s3_blink_offline() {
    // As esp32.rs R5: GPIO2 toggles every millisecond after the boot.
    assert!(
        std::env::var_os("ESP32S3_ROM_PATH").is_some(),
        "offline run needs ESP32S3_ROM_PATH (R10)"
    );
    let firmware = package().join("examples/esp32s3/blink.bin");
    let (child, mut client, work) = serve(
        "esp32",
        &[
            "--target",
            "esp32s3",
            "--firmware",
            firmware.to_str().unwrap(),
        ],
    );
    client.pinmap_modes("esp32s3", &[("GPIO2", "out")]);
    let found = edges(client, child, work, "GPIO2", 60 * MS, 20 * MS);
    assert!(found.len() >= 10, "{found:?}");
    let first = found[0].0 / MS * MS;
    assert_period(&found, first, MS, 10_000_000, 10);
}

#[test]
#[ignore = "needs MSPICE_EMU_PACKAGE_DIR (unpacked package; CI package job)"]
fn package_runs_stm32_blink() {
    // As stm32.rs C3: PA5 toggles every 500 ms, exact to 1 us.
    for (chip, family) in [("stm32f4", "f4"), ("stm32g0", "g0")] {
        let firmware = package().join(format!("examples/stm32/{family}/blink.elf"));
        let (child, mut client, work) = serve(
            chip,
            &["--target", chip, "--firmware", firmware.to_str().unwrap()],
        );
        client.pinmap_modes(chip, &[("PA5", "out")]);
        let found = edges(client, child, work, "PA5", 1_600 * MS, 1_600 * MS);
        assert_period(&found, 500 * MS, 500 * MS, MS / 1000, 3);
    }
}

#[test]
#[ignore = "needs MSPICE_EMU_PACKAGE_DIR (unpacked package; CI package job)"]
fn package_runs_rtl_blink() {
    // As rtl.rs C7 (needs perl, make and g++ on the machine, R9).
    let design =
        std::env::temp_dir().join(format!("mspice-emu-pkgrun-{}-design", std::process::id()));
    let _ = std::fs::remove_dir_all(&design);
    std::fs::create_dir_all(&design).unwrap();
    // Embedded at compile time: the test runs without the repository.
    std::fs::write(
        design.join("blink.v"),
        include_bytes!("../../examples/rtl/blink.v"),
    )
    .unwrap();
    std::fs::write(
        design.join("blink.pins"),
        include_bytes!("../../examples/rtl/blink.pins"),
    )
    .unwrap();
    let (child, mut client, work) = serve(
        "rtl",
        &[
            "--target",
            "rtl_verilator",
            "--design",
            design.join("blink.v").to_str().unwrap(),
            "--pins",
            design.join("blink.pins").to_str().unwrap(),
            "--clock-hz",
            "50000000",
        ],
    );
    client.pinmap_modes("rtl_verilator", &[("led", "out")]);
    let found = edges(client, child, work, "led", 100_000_000, 100_000_000);
    std::fs::remove_dir_all(&design).unwrap();
    assert_eq!(
        found,
        (1..=5u64)
            .map(|n| (n * 20_000_000, u8::from(n % 2 == 1)))
            .collect::<Vec<_>>()
    );
}
