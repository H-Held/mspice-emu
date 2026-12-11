// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! Targets `esp32s3` (emu#006) and `esp32` (emu#021): the Espressif QEMU
//! fork with the mspice-emu bridge (`qemu/hooks/`, `qemu/patches/`, built
//! by `scripts/build-qemu.sh`) runs as a child process. The bridge object
//! `mspice-emu` speaks the line protocol of [`crate::line_child`] on
//! stdin/stdout, times in ps. [`Chip`] holds what differs per chip.
//!
//! Time: `-icount shift=2,sleep=off,align=off`. Every instruction takes
//! 4 ns of virtual time and the clock does not depend on the host, so two
//! runs give the same events. Idle time (WAITI) jumps to the next timer.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use crate::child::require_files;
use crate::line_child::{LineChild, Wire};
use crate::{Adapter, Error, Level, PinCaps, SimTime, Stop, UartEvent};

/// QEMU built by `scripts/build-qemu.sh`, relative to the repository root.
#[cfg(not(windows))]
pub const PROGRAM: &str = "downloads/esp32/qemu/bin/qemu-system-xtensa";
/// QEMU of the Windows package (`scripts/build-qemu-windows.sh`, emu#018 R1).
#[cfg(windows)]
pub const PROGRAM: &str = "downloads/esp32/qemu/bin/qemu-system-xtensa.exe";
/// Null device for QEMU's log file (`-D`): `/dev/null` does not exist on Windows.
const NULL_DEVICE: &str = if cfg!(windows) { "NUL" } else { "/dev/null" };
/// ESP32 ROM images (PRO and APP core), fetched by
/// `scripts/fetch-esp32-rom.sh` with pinned SHA-256 (emu#021 R4).
pub const ESP32_ROMS: [&str; 2] = [
    "downloads/esp32/rom/esp32-v3-rom.bin",
    "downloads/esp32/rom/esp32-v3-rom-app.bin",
];
const ESP32_ROM_DIR: &str = "downloads/esp32/rom";
const BIOS_DIR: &str = "downloads/esp32/qemu/share/qemu";
/// Virtual ns per instruction: 2^ICOUNT_SHIFT.
const ICOUNT_SHIFT: u32 = 2;

/// What differs between the QEMU targets.
#[derive(Debug)]
pub struct Chip {
    /// Target id and QEMU machine (`-M`).
    pub id: &'static str,
    /// Name in messages.
    pub name: &'static str,
    /// Chip ID in the extended header of the bootloader image (offset 12).
    chip_id: u16,
    /// Flash offset of the bootloader image.
    boot_offset: u64,
    pins: &'static [&'static str],
    /// Default UART pins of ESP-IDF: (TX, RX) per UART.
    uart_pins: &'static [(&'static str, &'static str)],
    /// Pins without an output driver.
    input_only: &'static [&'static str],
    /// Inputs latched at the rising edge of `EN` (emu#023); empty: no `EN`.
    strapping: &'static [&'static str],
    /// Files QEMU needs besides [`PROGRAM`].
    roms: &'static [&'static str],
    /// ROM found or downloaded at start ([`crate::rom`], emu#018 R10):
    /// searched before `data_dirs`.
    rom_download: bool,
    /// QEMU data folders (`-L`), searched in this order.
    data_dirs: &'static [&'static str],
    uart_tx_pin: fn(&str) -> String,
}

/// ESP32-S3 (emu#006). No GPIO22 to GPIO25 on this chip; then the chip
/// enable `EN` (CHIP_PU, input only, emu#023).
pub static ESP32S3: Chip = Chip {
    id: "esp32s3",
    name: "ESP32-S3",
    chip_id: 9,
    boot_offset: 0,
    pins: &[
        "GPIO0", "GPIO1", "GPIO2", "GPIO3", "GPIO4", "GPIO5", "GPIO6", "GPIO7", "GPIO8", "GPIO9",
        "GPIO10", "GPIO11", "GPIO12", "GPIO13", "GPIO14", "GPIO15", "GPIO16", "GPIO17", "GPIO18",
        "GPIO19", "GPIO20", "GPIO21", "GPIO26", "GPIO27", "GPIO28", "GPIO29", "GPIO30", "GPIO31",
        "GPIO32", "GPIO33", "GPIO34", "GPIO35", "GPIO36", "GPIO37", "GPIO38", "GPIO39", "GPIO40",
        "GPIO41", "GPIO42", "GPIO43", "GPIO44", "GPIO45", "GPIO46", "GPIO47", "GPIO48", "EN",
    ],
    uart_pins: &[("GPIO43", "GPIO44"), ("GPIO17", "GPIO18")],
    input_only: &[],
    // emu#023 R1: GPIO0 and GPIO46 (boot mode), GPIO45 (VDD_SPI), GPIO3
    // (JTAG source).
    strapping: &["GPIO0", "GPIO3", "GPIO45", "GPIO46"],
    // The ROM is not shipped in the package (emu#018 R10).
    roms: &[],
    rom_download: true,
    data_dirs: &[BIOS_DIR],
    uart_tx_pin: esp32s3_uart_tx_pin,
};

/// ESP32 (emu#021). Pins of ESP-IDF's `SOC_GPIO_VALID_GPIO_MASK`; GPIO34 to
/// GPIO39 are inputs only.
pub static ESP32: Chip = Chip {
    id: "esp32",
    name: "ESP32",
    chip_id: 0,
    boot_offset: 0x1000,
    pins: &[
        "GPIO0", "GPIO1", "GPIO2", "GPIO3", "GPIO4", "GPIO5", "GPIO6", "GPIO7", "GPIO8", "GPIO9",
        "GPIO10", "GPIO11", "GPIO12", "GPIO13", "GPIO14", "GPIO15", "GPIO16", "GPIO17", "GPIO18",
        "GPIO19", "GPIO20", "GPIO21", "GPIO22", "GPIO23", "GPIO25", "GPIO26", "GPIO27", "GPIO32",
        "GPIO33", "GPIO34", "GPIO35", "GPIO36", "GPIO37", "GPIO38", "GPIO39",
    ],
    uart_pins: &[
        ("GPIO1", "GPIO3"),
        ("GPIO10", "GPIO9"),
        ("GPIO17", "GPIO16"),
    ],
    input_only: &["GPIO34", "GPIO35", "GPIO36", "GPIO37", "GPIO38", "GPIO39"],
    // No `EN` and strapping inputs on the ESP32 machine (emu#023 is ESP32-S3).
    strapping: &[],
    roms: &ESP32_ROMS,
    rom_download: false,
    data_dirs: &[ESP32_ROM_DIR, BIOS_DIR],
    uart_tx_pin: esp32_uart_tx_pin,
};

fn gpio_name(field: &str) -> String {
    format!("GPIO{field}")
}

/// TX pin of UART `field`; `U<n>TXD` for a UART without default pins.
fn uart_tx_pin(chip: &Chip, field: &str) -> String {
    match field
        .parse::<usize>()
        .ok()
        .and_then(|uart| chip.uart_pins.get(uart))
    {
        Some((tx, _)) => (*tx).to_string(),
        None => format!("U{field}TXD"),
    }
}

fn esp32s3_uart_tx_pin(field: &str) -> String {
    uart_tx_pin(&ESP32S3, field)
}

fn esp32_uart_tx_pin(field: &str) -> String {
    uart_tx_pin(&ESP32, field)
}

/// Checks a flash image for `chip`: size 2, 4, 8 or 16 MiB (QEMU's flash
/// model), the bootloader image header at its flash offset (ESP32-S3 0,
/// ESP32 0x1000): magic 0xE9 and the chip ID in the extended header (offset
/// 12): 9 ESP32-S3, 0 ESP32.
pub fn check_flash_image(chip: &Chip, path: &Path) -> Result<(), Error> {
    let invalid = || Error::FlashImage {
        path: path.display().to_string(),
        chip: chip.name,
    };
    let mut file = File::open(path).map_err(|_| invalid())?;
    let size = file.metadata().map_err(|_| invalid())?.len();
    if ![2u64, 4, 8, 16].iter().any(|mib| size == mib << 20) {
        return Err(invalid());
    }
    let mut header = [0u8; 16];
    file.seek(SeekFrom::Start(chip.boot_offset))
        .and_then(|_| file.read_exact(&mut header))
        .map_err(|_| invalid())?;
    let chip_id = u16::from_le_bytes([header[12], header[13]]);
    if header[0] != 0xE9 || chip_id != chip.chip_id {
        return Err(invalid());
    }
    Ok(())
}

#[derive(Debug)]
pub struct Qemu {
    chip: &'static Chip,
    child: LineChild,
}

impl Qemu {
    /// Starts QEMU for `chip` with the flash image `firmware` and waits for
    /// `ready`.
    pub fn start(chip: &'static Chip, firmware: &Path) -> Result<Self, Error> {
        let files: Vec<&Path> = std::iter::once(PROGRAM)
            .chain(chip.roms.iter().copied())
            .map(Path::new)
            .collect();
        require_files(chip.id, "esp32", &files)?;
        // Local checks first: no ROM download for an invalid firmware.
        check_flash_image(chip, firmware)?;
        // ESP32-S3 ROM: from the QEMU build, ESP32S3_ROM_PATH, the cache or
        // a download (emu#018 R10); the package does not ship it. Searched
        // first, then the data folders of the chip.
        let mut dirs = Vec::new();
        if chip.rom_download {
            dirs.push(crate::rom::rom_dir(&crate::rom::RomSource {
                env: std::env::var_os(crate::rom::ROM_ENV).map(std::path::PathBuf::from),
                build_dir: Some(crate::paths::resolve(BIOS_DIR)),
                cache: crate::paths::cache_dir(),
                sha256: crate::rom::ROM_SHA256,
                download: &crate::rom::curl_download,
            })?);
        }
        dirs.extend(chip.data_dirs.iter().map(|dir| crate::paths::resolve(dir)));
        // snapshot=on: flash writes of the guest (ROM download, NVS) stay in
        // QEMU and never change the firmware file (emu#023).
        let drive = format!("file={},if=mtd,format=raw,snapshot=on", firmware.display());
        let icount = format!("shift={ICOUNT_SHIFT},sleep=off,align=off");
        let mut args: Vec<std::ffi::OsString> = [
            "-M",
            chip.id,
            "-display",
            "none",
            "-monitor",
            "none",
            "-serial",
            "null",
            "-nic",
            "none",
            // A guest reset (panic, watchdog, esp_restart) ends QEMU instead
            // of starting the firmware again unseen: EMU010 during the run.
            "-no-reboot",
            // qemu_log ("Adding SPI flash device") off stderr.
            "-D",
            NULL_DEVICE,
        ]
        .into_iter()
        .map(Into::into)
        .collect();
        for dir in &dirs {
            args.extend(["-L".into(), dir.clone().into_os_string()]);
        }
        args.extend(
            [
                "-drive",
                &drive,
                "-icount",
                &icount,
                "-object",
                "mspice-emu,id=mspice",
            ]
            .map(std::ffi::OsString::from),
        );
        let wire = Wire {
            program: PROGRAM,
            unit_ps: 1,
            pin_name: gpio_name,
            uart_pin: chip.uart_tx_pin,
        };
        Ok(Self {
            chip,
            child: LineChild::start(wire, args, chip.pins)?,
        })
    }
}

impl Adapter for Qemu {
    fn pins(&self) -> &[String] {
        self.child.pins()
    }

    fn stopper(&self) -> Option<crate::Stopper> {
        Some(self.child.stopper())
    }

    fn now(&self) -> SimTime {
        self.child.now()
    }

    fn level(&self, pin: &str) -> Result<Level, Error> {
        self.child.level(pin)
    }

    fn advance(&mut self, until: SimTime) -> Result<Stop, Error> {
        self.child.advance(until)
    }

    fn caps(&self, pin: &str) -> PinCaps {
        pin_caps(self.chip, pin)
    }

    fn input_edge(&mut self, time: SimTime, pin: &str, level: Level) -> Result<(), Error> {
        let field = match pin {
            "EN" if has_en(self.chip) => "EN",
            _ if self.chip.strapping.contains(&pin) => &pin["GPIO".len()..],
            // UART RX pins: bytes come as `uart`, edges are not modelled.
            _ => return Ok(()),
        };
        let level = u8::from(level == Level::High);
        self.child
            .send(&format!("input {} {field} {level}", time.as_ps()))
    }

    fn output_refused(&self, pin: &str) -> Option<String> {
        self.chip
            .input_only
            .contains(&pin)
            .then(|| format!("{pin} is input-only on {}", self.chip.id))
    }

    fn uart_receiver(&self, pin: &str) -> bool {
        self.chip.uart_pins.iter().any(|(_, rx)| *rx == pin)
    }

    fn capabilities(&self) -> Vec<String> {
        vec!["pwm".to_string(), "uart".to_string()]
    }

    fn input_uart(&mut self, uart: &UartEvent) -> Result<(), Error> {
        let Some(index) = self
            .chip
            .uart_pins
            .iter()
            .position(|(_, rx)| *rx == uart.pin)
        else {
            return Ok(());
        };
        let frame_ps = frame_bits(&uart.format) * 1_000_000_000_000 / uart.baud.max(1);
        for (offset, byte) in uart.data.iter().enumerate() {
            let time = uart.time.as_ps() + offset as u64 * frame_ps;
            self.child.send(&format!("uart {time} {index} {byte}"))?;
        }
        Ok(())
    }

    fn discard_inputs_after(&mut self, time: SimTime) -> Result<(), Error> {
        self.child.send(&format!("discard {}", time.as_ps()))
    }
}

/// Bits per frame of `8N1`-like formats: start, data, parity, stop.
fn frame_bits(format: &str) -> u64 {
    let bytes = format.as_bytes();
    let data = bytes
        .first()
        .map_or(8, |b| u64::from(b.saturating_sub(b'0')));
    let parity = u64::from(bytes.get(1).is_some_and(|b| *b != b'N'));
    let stop = bytes
        .get(2)
        .map_or(1, |b| u64::from(b.saturating_sub(b'0')));
    1 + data + parity + stop
}

/// The chip has the `EN` input (ESP32-S3, emu#023).
fn has_en(chip: &Chip) -> bool {
    chip.pins.contains(&"EN")
}

/// `EN` and input-only pins have no output; `EN`, strapping and UART RX
/// pins are inputs.
fn pin_caps(chip: &Chip, pin: &str) -> PinCaps {
    let en = pin == "EN" && has_en(chip);
    PinCaps {
        output: !en && !chip.input_only.contains(&pin),
        input: en
            || chip.strapping.contains(&pin)
            || chip.uart_pins.iter().any(|(_, rx)| *rx == pin),
        adc: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pins_and_uart_names() {
        assert_eq!(gpio_name("2"), "GPIO2");
        assert_eq!(esp32s3_uart_tx_pin("0"), "GPIO43");
        assert_eq!(esp32s3_uart_tx_pin("1"), "GPIO17");
        assert_eq!(esp32s3_uart_tx_pin("2"), "U2TXD");
        assert!(ESP32S3.pins.contains(&"GPIO2") && !ESP32S3.pins.contains(&"GPIO22"));
        assert_eq!(frame_bits("8N1"), 10);
        assert_eq!(frame_bits("8E2"), 12);
        assert_eq!(frame_bits("7O1"), 10);
    }

    /// emu#018 R1: the log goes to a null device that exists on this system
    /// (`/dev/null` is no file on Windows: QEMU stopped with "could not open").
    #[test]
    fn log_goes_to_the_null_device_of_this_system() {
        let device = std::fs::OpenOptions::new().write(true).open(NULL_DEVICE);
        assert!(device.is_ok(), "{NULL_DEVICE}: {device:?}");
        assert_eq!(NULL_DEVICE == "NUL", cfg!(windows));
    }

    /// emu#018 R1: the program name has the suffix of this system, so the
    /// availability check (`Path::exists`) finds `qemu-system-xtensa.exe`.
    #[test]
    fn program_has_the_executable_suffix_of_this_system() {
        let suffix = std::env::consts::EXE_SUFFIX;
        assert!(
            PROGRAM.ends_with(&format!("qemu-system-xtensa{suffix}")),
            "{PROGRAM}"
        );
    }

    #[test]
    fn esp32_pins_and_uart_names() {
        // emu#021 R1: ESP-IDF's valid GPIOs, UART0 to UART2 default pins.
        assert_eq!(ESP32.pins.len(), 35);
        for pin in ["GPIO0", "GPIO20", "GPIO33", "GPIO39"] {
            assert!(ESP32.pins.contains(&pin), "{pin}");
        }
        for pin in ["GPIO24", "GPIO28", "GPIO31", "GPIO40"] {
            assert!(!ESP32.pins.contains(&pin), "{pin}");
        }
        assert_eq!(esp32_uart_tx_pin("0"), "GPIO1");
        assert_eq!(esp32_uart_tx_pin("1"), "GPIO10");
        assert_eq!(esp32_uart_tx_pin("2"), "GPIO17");
        assert_eq!(esp32_uart_tx_pin("3"), "U3TXD");
        assert!(ESP32.input_only.iter().all(|pin| ESP32.pins.contains(pin)));
    }

    #[test]
    fn en_and_strapping_pins_are_inputs() {
        // emu#023 R1
        assert_eq!(ESP32S3.pins.last(), Some(&"EN"));
        let caps = |pin| {
            let caps = pin_caps(&ESP32S3, pin);
            (caps.output, caps.input)
        };
        assert_eq!(caps("EN"), (false, true));
        for pin in ["GPIO0", "GPIO3", "GPIO45", "GPIO46", "GPIO44"] {
            assert_eq!(caps(pin), (true, true), "{pin}");
        }
        // Negative: other pins stay output only.
        for pin in ["GPIO2", "GPIO43", "GPIO1"] {
            assert_eq!(caps(pin), (true, false), "{pin}");
        }
        // emu#021: no EN on the ESP32; GPIO0 is no strapping input there.
        assert!(!ESP32.pins.contains(&"EN"));
        let esp32 = pin_caps(&ESP32, "GPIO0");
        assert_eq!((esp32.output, esp32.input), (true, false));
    }
}
