// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! ESP32 and ESP32-S3 memory (emu#022): `modules`, `serve --module`,
//! `mem`, runtime report of the `mspice_mem` component. Module of
//! `esp32.rs`, so the CI job `emulators` runs its `speed_medium` tests.

use std::path::Path;
use std::process::Command;

use super::common::{finish, spawn_in};
use super::{PROGRAM, ROM, root, temp_dir, touch};

/// Exit code, stdout, stderr of `mspice-emu <args>` in `dir`.
fn run_in(dir: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_mspice-emu"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    (
        output.status.code(),
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap(),
    )
}

// ---------------------------------------------------------------- fast

#[test]
fn modules_lists_both_chips_with_sizes() {
    // C1
    let (code, stdout, stderr) = run_in(&root(), &["modules"]);
    assert_eq!((code, stderr.as_str()), (Some(0), ""));
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 21, "{stdout}");
    assert_eq!(
        lines[0],
        "name                    chip     sram     rtc fast  rtc slow  psram        flash"
    );
    for line in [
        "esp32-wroom-32e-n4      esp32    520 KiB  8 KiB     8 KiB     none         4 MiB",
        "esp32-wrover-e-n16r8    esp32    520 KiB  8 KiB     8 KiB     8 MiB quad   16 MiB",
        "esp32-s3-wroom-1-n8r2   esp32s3  512 KiB  8 KiB     8 KiB     2 MiB quad   8 MiB",
        "esp32-s3-wroom-1-n16r8  esp32s3  512 KiB  8 KiB     8 KiB     8 MiB octal  16 MiB",
    ] {
        assert!(lines.contains(&line), "{line}\n{stdout}");
    }
    let (code, stdout, _) = run_in(&root(), &["modules", "--json"]);
    assert_eq!(code, Some(0));
    assert!(stdout.starts_with(
        "[{\"name\":\"esp32-wroom-32e-n4\",\"chip\":\"esp32\",\"sram_kib\":520,\"rtc_fast_kib\":8,\"rtc_slow_kib\":8,\"psram_mib\":0,\"psram_mode\":\"none\",\"flash_mib\":4},"
    ));
    assert_eq!(stdout.matches("\"name\"").count(), 20);
    // Negative: extra argument.
    let (code, stdout, stderr) = run_in(&root(), &["modules", "--json", "x"]);
    assert_eq!((code, stdout.as_str()), (Some(2), ""));
    assert_eq!(
        stderr,
        "error EMU006: unexpected argument 'x'; see 'mspice-emu --help'\n"
    );
}

#[test]
fn unknown_module_is_emu041() {
    // C2: serve and mem.
    for args in [
        &[
            "serve",
            "--target",
            "esp32s3",
            "--module",
            "nope",
            "--firmware",
            "x.bin",
        ][..],
        &["mem", "x.elf", "--module", "nope"][..],
    ] {
        let (code, stdout, stderr) = run_in(&root(), args);
        assert_eq!((code, stdout.as_str()), (Some(1), ""), "{args:?}");
        assert_eq!(
            stderr,
            "error EMU041: unknown module 'nope'; see 'mspice-emu modules'\n"
        );
    }
}

#[test]
fn module_of_another_chip_is_emu042() {
    for (target, module, chip) in [
        ("esp32", "esp32-s3-wroom-1-n8", "esp32s3"),
        ("esp32s3", "esp32-wroom-32e-n4", "esp32"),
        ("atmega328p", "esp32-wroom-32e-n4", "esp32"),
    ] {
        let args = [
            "serve",
            "--target",
            target,
            "--module",
            module,
            "--firmware",
            "x",
        ];
        let (code, stdout, stderr) = run_in(&root(), &args);
        assert_eq!((code, stdout.as_str()), (Some(1), ""), "{target}");
        assert_eq!(
            stderr,
            format!("error EMU042: module '{module}' is for {chip}, not for target '{target}'\n")
        );
    }
}

#[test]
fn image_larger_than_module_flash_is_emu043() {
    // R2: 8 MiB ESP32-S3 image on a 4 MiB module; checked before QEMU
    // starts (empty QEMU and ROM files are enough).
    let dir = temp_dir("esp-mem-flash");
    touch(&dir, &[PROGRAM, ROM]);
    let mut image = vec![0xFFu8; 8 << 20];
    image[0] = 0xE9;
    image[12] = 9;
    image[13] = 0;
    std::fs::write(dir.join("eight.bin"), image).unwrap();
    let args = [
        "serve",
        "--target",
        "esp32s3",
        "--module",
        "esp32-s3-wroom-1-n4",
        "--firmware",
        "eight.bin",
    ];
    let (code, stdout, stderr) = finish(spawn_in(&dir, &args));
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!((code, stdout.as_str()), (Some(1), ""));
    assert_eq!(
        stderr,
        "error EMU043: flash image 'eight.bin' has 8388608 bytes, more than the 4194304 bytes flash of module 'esp32-s3-wroom-1-n4'\n"
    );
}

#[test]
fn mem_arguments() {
    let cases: [(&[&str], &str); 5] = [
        (&["mem"], "missing ELF file"),
        (&["mem", "a.elf"], "missing option '--module'"),
        (
            &["mem", "a.elf", "--module"],
            "missing value for '--module'",
        ),
        (&["mem", "a.elf", "b.elf"], "unexpected argument 'b.elf'"),
        (
            &["mem", "a.elf", "--json", "--json"],
            "unexpected argument '--json'",
        ),
    ];
    for (args, reason) in cases {
        let (code, stdout, stderr) = run_in(&root(), args);
        assert_eq!((code, stdout.as_str()), (Some(2), ""), "{args:?}");
        assert_eq!(
            stderr,
            format!("error EMU006: {reason}; see 'mspice-emu --help'\n")
        );
    }
}

#[test]
fn mem_on_a_file_that_is_not_an_elf_is_emu011() {
    // C9
    let (code, stdout, stderr) = run_in(
        &root(),
        &["mem", "README.md", "--module", "esp32-s3-wroom-1-n8"],
    );
    assert_eq!((code, stdout.as_str()), (Some(1), ""));
    assert_eq!(
        stderr,
        "error EMU011: firmware 'README.md' not found or not an Xtensa ELF\n"
    );
}

// ---------------------------------------------------------------- QEMU

#[cfg(target_os = "linux")]
mod speed_medium {
    use std::process::Child;

    use super::super::client::Client;
    use super::super::common::read_listening;
    use super::*;
    use mspice_emu_bridge::protocol::{Encoding, Message};

    const MS: u64 = 1_000_000_000;
    const CHUNK: u64 = 20 * MS;
    /// Virtual time of a `mem` run: the last report line comes at about
    /// 70 ms (ESP32-S3) and 46 ms (ESP32).
    const MEM_RUN_MS: u64 = 150;

    fn build(chip: &str, name: &str) -> String {
        format!("downloads/examples/{chip}/build-{name}/{name}.elf")
    }

    /// Used bytes per memory type from esp-idf-size (the tool behind
    /// `idf.py size`) in the Python environment of
    /// `scripts/build-examples-esp32.sh`, CSV summary.
    fn idf_size(elf: &str) -> Vec<(String, u64)> {
        let map = elf.replace(".elf", ".map");
        let output = Command::new("downloads/esp32/python/bin/python")
            .current_dir(root())
            .args(["-m", "esp_idf_size", "--format", "csv", &map])
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        let text = String::from_utf8(output.stdout).unwrap();
        // Rows `"<type>","<used>",...`; section rows start with a dot.
        text.lines()
            .skip(1)
            .filter_map(|line| {
                let mut fields = line.split(',');
                let name = fields.next()?.trim_matches('"');
                if name.starts_with('.') {
                    return None;
                }
                Some((
                    name.to_string(),
                    fields.next()?.trim_matches('"').parse().ok()?,
                ))
            })
            .collect()
    }

    /// `(region, used)` of `mem --json` (without the app row).
    fn mem_used(json: &str) -> Vec<(String, u64)> {
        json.split("{\"name\":\"")
            .skip(2)
            .map(|part| {
                let (name, rest) = part.split_once('"').unwrap();
                let used = rest
                    .split_once("\"used\":")
                    .unwrap()
                    .1
                    .split(',')
                    .next()
                    .unwrap();
                (name.to_string(), used.parse().unwrap())
            })
            .collect()
    }

    #[test]
    fn mem_equals_idf_size() {
        // C5: used bytes per region, both chips, 0 bytes off.
        for (chip, module) in [
            ("esp32s3", "esp32-s3-wroom-1-n8r2"),
            ("esp32", "esp32-wroom-32e-n4"),
        ] {
            for name in ["blink", "mem"] {
                let elf = build(chip, name);
                let (code, stdout, stderr) =
                    run_in(&root(), &["mem", &elf, "--module", module, "--json"]);
                assert_eq!((code, stderr.as_str()), (Some(0), ""), "{elf}");
                let mut ours = mem_used(&stdout);
                let mut reference = idf_size(&elf);
                ours.sort();
                reference.sort();
                assert!(ours.len() >= 5, "{stdout}");
                assert_eq!(ours, reference, "{elf}");
            }
        }
    }

    /// Partition table with one factory app partition of `size` bytes.
    fn table(size: u32) -> Vec<u8> {
        let mut data = Vec::new();
        for (label, kind, subtype, offset, size) in [
            ("nvs", 1u8, 2u8, 0x9000u32, 0x6000u32),
            ("factory", 0, 0, 0x10000, size),
        ] {
            data.extend_from_slice(&[0xAA, 0x50, kind, subtype]);
            data.extend_from_slice(&offset.to_le_bytes());
            data.extend_from_slice(&size.to_le_bytes());
            let mut name = [0u8; 16];
            name[..label.len()].copy_from_slice(label.as_bytes());
            data.extend_from_slice(&name);
            data.extend_from_slice(&[0; 4]);
        }
        data.resize(0xC00, 0xFF);
        data
    }

    #[test]
    fn app_partition_overflow_is_emu040() {
        // C6 negative, C10 positive: the blink app (about 150 KB) in a
        // 64 KiB and in a 1 MiB partition.
        let dir = temp_dir("esp-mem-part");
        let elf = build("esp32s3", "blink");
        let bin = std::fs::metadata(root().join(elf.replace(".elf", ".bin")))
            .unwrap()
            .len();
        assert!(bin > 65536 && bin < 1 << 20, "{bin}");
        let small = dir.join("small.bin");
        let big = dir.join("big.bin");
        std::fs::write(&small, table(0x10000)).unwrap();
        std::fs::write(&big, table(0x10_0000)).unwrap();
        let mem = |table: &Path| {
            run_in(
                &root(),
                &[
                    "mem",
                    &elf,
                    "--module",
                    "esp32-s3-wroom-1-n8",
                    "--partitions",
                    table.to_str().unwrap(),
                ],
            )
        };
        let (code, stdout, stderr) = mem(&small);
        assert_eq!((code, stdout.as_str()), (Some(1), ""));
        assert_eq!(
            stderr,
            format!(
                "error EMU040: app image {bin} bytes does not fit partition 'factory' of 65536 bytes\n"
            )
        );
        let (code, stdout, stderr) = mem(&big);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!((code, stderr.as_str()), (Some(0), ""));
        let free = (1u64 << 20) - bin;
        let app = stdout
            .lines()
            .find(|line| line.starts_with("app 'factory'"))
            .unwrap();
        assert_eq!(
            app.split_whitespace().skip(2).collect::<Vec<_>>(),
            [bin.to_string(), free.to_string(), "1048576".to_string()]
        );
    }

    /// Runs `firmware` on `target` with `extra` options for `ms` of
    /// virtual time with GPIO `tx` (UART0) mapped; returns UART0 text, the
    /// exit code and the rest of stdout (the report).
    fn run_firmware(
        target: &str,
        firmware: &str,
        tx: &str,
        extra: &[&str],
        ms: u64,
    ) -> (String, Option<i32>, String, String) {
        let mut args = vec![
            "serve",
            "--target",
            target,
            "--firmware",
            firmware,
            "--encoding",
            "json",
        ];
        args.extend(extra);
        let mut child: Child = spawn_in(&root(), &args);
        let Ok(spec) = read_listening(&mut child) else {
            let (code, _, stderr) = finish(child);
            panic!("serve did not start (exit {code:?}): {stderr}");
        };
        let mut client = Client::connect(&spec, Encoding::Json);
        client.hello_with(&["uart"]);
        client.pinmap_modes(target, &[(tx, "out")]);
        let mut text = Vec::new();
        let mut t_acc = 0;
        while t_acc < ms * MS {
            for message in client.advance((t_acc + CHUNK).min(ms * MS)).unwrap() {
                match message {
                    Message::Stopped { at, .. } => t_acc = at,
                    Message::Uart(uart) => text.extend(uart.data),
                    _ => {}
                }
            }
        }
        client.bye();
        let (code, stdout, stderr) = finish(child);
        (
            String::from_utf8_lossy(&text).into_owned(),
            code,
            stdout,
            stderr,
        )
    }

    /// `<what> <n> bytes` in `line` as n.
    fn number(line: &str, what: &str) -> u64 {
        line.split(what)
            .nth(1)
            .unwrap()
            .split_whitespace()
            .next()
            .unwrap()
            .parse()
            .unwrap()
    }

    #[test]
    fn module_flash_and_psram_on_esp32s3() {
        // C3, C7: 8 MiB flash, 2 MiB quad PSRAM; 100 KiB internal and
        // 1 MiB PSRAM taken by the firmware.
        let dir = temp_dir("esp-mem-json");
        let json = dir.join("report.json");
        let (uart, code, report, stderr) = run_firmware(
            "esp32s3",
            "downloads/examples/esp32s3/mem.bin",
            "GPIO43",
            &[
                "--module",
                "esp32-s3-wroom-1-n8r2",
                "--mem-report",
                json.to_str().unwrap(),
            ],
            MEM_RUN_MS,
        );
        assert_eq!(code, Some(0), "{stderr}");
        assert!(
            uart.contains("flash 8 MB\r\n") || uart.contains("flash 8 MB\n"),
            "{uart}"
        );
        assert!(uart.contains("psram 2 MB"), "{uart}");
        assert!(uart.contains("mem done"), "{uart}");
        let lines: Vec<&str> = report.lines().collect();
        assert_eq!(lines.len(), 4, "{report}");
        assert_eq!(
            lines[0],
            "module esp32-s3-wroom-1-n8r2: esp32s3, SRAM 512 KiB, RTC FAST 8 KiB, RTC SLOW 8 KiB, PSRAM 2 MiB quad, flash 8 MiB"
        );
        let drop = number(lines[1], "drop ");
        assert!(
            lines[1].starts_with("heap: internal min free at start "),
            "{report}"
        );
        assert!(
            (100 * 1024 - 2048..=100 * 1024 + 2048).contains(&drop),
            "{report}"
        );
        assert!(lines[2].starts_with("heap: spiram "), "{report}");
        let spiram_drop = number(lines[2], "drop ");
        assert!(
            ((1 << 20) - 2048..=(1 << 20) + 2048).contains(&spiram_drop),
            "{report}"
        );
        assert!(number(lines[3], "min free ") > 0, "{report}");
        let json = std::fs::read_to_string(&json).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(
            json.starts_with("{\"module\":{\"name\":\"esp32-s3-wroom-1-n8r2\""),
            "{json}"
        );
        assert!(
            json.contains("\"hooks\":true,\"internal\":{\"start_min_free\":"),
            "{json}"
        );
        assert!(json.ends_with("}\n"), "{json}");
    }

    #[test]
    fn module_without_psram_on_esp32s3() {
        // C4: the firmware probes PSRAM and finds none; 16 MiB flash.
        let (uart, code, report, stderr) = run_firmware(
            "esp32s3",
            "downloads/examples/esp32s3/mem.bin",
            "GPIO43",
            &["--module", "esp32-s3-wroom-1-n16"],
            MEM_RUN_MS,
        );
        assert_eq!(code, Some(0), "{stderr}");
        assert!(uart.contains("flash 16 MB"), "{uart}");
        assert!(uart.contains("psram none"), "{uart}");
        assert!(
            report.contains(
                "heap: spiram none (firmware uses PSRAM, module 'esp32-s3-wroom-1-n16' has none)\n"
            ),
            "{report}"
        );
    }

    #[test]
    fn octal_module_with_quad_firmware_finds_no_psram() {
        // The firmware is built for quad PSRAM; the module has octal PSRAM,
        // which answers only octal commands: no PSRAM, as on the board.
        let (uart, code, report, stderr) = run_firmware(
            "esp32s3",
            "downloads/examples/esp32s3/mem.bin",
            "GPIO43",
            &["--module", "esp32-s3-wroom-1-n8r8"],
            MEM_RUN_MS,
        );
        assert_eq!(code, Some(0), "{stderr}");
        assert!(uart.contains("psram none"), "{uart}");
        assert!(
            report.contains("heap: spiram none (firmware uses PSRAM, none found)\n"),
            "{report}"
        );
    }

    #[test]
    fn firmware_without_hooks_is_not_reported() {
        // C8: blink has no mspice_mem component; exit 0.
        let (_, code, report, stderr) = run_firmware(
            "esp32s3",
            "downloads/examples/esp32s3/blink.bin",
            "GPIO43",
            &["--module", "esp32-s3-wroom-1-n4"],
            100,
        );
        // stderr: EMU014 for the unmapped GPIO2 of blink.
        assert_eq!(code, Some(0), "{stderr}");
        assert_eq!(
            report,
            "module esp32-s3-wroom-1-n4: esp32s3, SRAM 512 KiB, RTC FAST 8 KiB, RTC SLOW 8 KiB, no PSRAM, flash 4 MiB\n\
             heap: not reported (firmware lacks hooks)\n"
        );
    }

    #[test]
    fn module_flash_and_psram_on_esp32() {
        // C3 on the ESP32: 8 MiB PSRAM module runs with QEMU's 4 MiB.
        let (uart, code, report, stderr) = run_firmware(
            "esp32",
            "downloads/examples/esp32/mem.bin",
            "GPIO1",
            &["--module", "esp32-wrover-e-n8r8"],
            MEM_RUN_MS,
        );
        assert_eq!(code, Some(0), "{stderr}");
        assert!(uart.contains("flash 8 MB"), "{uart}");
        assert!(uart.contains("psram 4 MB"), "{uart}");
        let drop = number(report.lines().nth(1).unwrap(), "drop ");
        assert!(
            (100 * 1024 - 2048..=100 * 1024 + 2048).contains(&drop),
            "{report}"
        );
        // C4 on the ESP32.
        let (uart, code, _, stderr) = run_firmware(
            "esp32",
            "downloads/examples/esp32/mem.bin",
            "GPIO1",
            &["--module", "esp32-wroom-32e-n4"],
            MEM_RUN_MS,
        );
        assert_eq!(code, Some(0), "{stderr}");
        assert!(
            uart.contains("flash 4 MB") && uart.contains("psram none"),
            "{uart}"
        );
    }
}
