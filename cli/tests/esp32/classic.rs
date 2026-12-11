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

/// Flash image start: magic, chip ID at offset 12.
fn image(size: usize, magic: u8, chip: u8) -> Vec<u8> {
    let mut bytes = vec![0xFF; size];
    bytes[0] = magic;
    bytes[12] = chip;
    bytes[13] = 0;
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
    // C8: chip ID 9 (ESP32-S3) on target esp32, and the reverse; chip ID 0
    // passes the check on esp32 (the empty QEMU stand-in then cannot start).
    let dir = temp_dir("esp32-image");
    touch(&dir, &[PROGRAM, ROMS[0], ROMS[1], super::ROM]);
    let mib = 1 << 20;
    std::fs::write(dir.join("s3.bin"), image(4 * mib, 0xE9, 9)).unwrap();
    std::fs::write(dir.join("esp32.bin"), image(4 * mib, 0xE9, 0)).unwrap();
    std::fs::write(dir.join("nomagic.bin"), image(4 * mib, 0x00, 0)).unwrap();
    std::fs::write(dir.join("3mib.bin"), image(3 * mib, 0xE9, 0)).unwrap();
    let s3_on_esp32 = serve_in(&dir, Some("s3.bin"));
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
