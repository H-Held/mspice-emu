// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! Target `esp32s3`: the Espressif QEMU fork with the mspice-emu bridge
//! (`qemu/hooks/`, `qemu/patches/`, built by `scripts/build-qemu.sh`) runs
//! as a child process. The bridge object `mspice-emu` speaks the line
//! protocol of [`crate::line_child`] on stdin/stdout, times in ps.
//!
//! Time: `-icount shift=2,sleep=off,align=off`. Every instruction takes
//! 4 ns of virtual time and the clock does not depend on the host, so two
//! runs give the same events. Idle time (WAITI) jumps to the next timer.

use std::fs::File;
use std::io::Read;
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
const BIOS_DIR: &str = "downloads/esp32/qemu/share/qemu";
/// Virtual ns per instruction: 2^ICOUNT_SHIFT.
const ICOUNT_SHIFT: u32 = 2;

/// ESP32-S3 GPIOs (no GPIO22 to GPIO25 on this chip).
const PINS: [&str; 45] = [
    "GPIO0", "GPIO1", "GPIO2", "GPIO3", "GPIO4", "GPIO5", "GPIO6", "GPIO7", "GPIO8", "GPIO9",
    "GPIO10", "GPIO11", "GPIO12", "GPIO13", "GPIO14", "GPIO15", "GPIO16", "GPIO17", "GPIO18",
    "GPIO19", "GPIO20", "GPIO21", "GPIO26", "GPIO27", "GPIO28", "GPIO29", "GPIO30", "GPIO31",
    "GPIO32", "GPIO33", "GPIO34", "GPIO35", "GPIO36", "GPIO37", "GPIO38", "GPIO39", "GPIO40",
    "GPIO41", "GPIO42", "GPIO43", "GPIO44", "GPIO45", "GPIO46", "GPIO47", "GPIO48",
];

/// Default UART pins of ESP-IDF: (TX, RX) of UART0 and UART1.
const UART_PINS: [(&str, &str); 2] = [("GPIO43", "GPIO44"), ("GPIO17", "GPIO18")];

const WIRE: Wire = Wire {
    program: PROGRAM,
    unit_ps: 1,
    pin_name: gpio_name,
    uart_pin: uart_tx_pin,
};

fn gpio_name(field: &str) -> String {
    format!("GPIO{field}")
}

fn uart_tx_pin(field: &str) -> String {
    match field
        .parse::<usize>()
        .ok()
        .and_then(|uart| UART_PINS.get(uart))
    {
        Some((tx, _)) => (*tx).to_string(),
        None => format!("U{field}TXD"),
    }
}

/// Checks the start of an ESP32-S3 flash image: size 2, 4, 8 or 16 MiB
/// (QEMU's flash model), image magic 0xE9 at offset 0 (bootloader image
/// header) and chip ID 9 (ESP32-S3) in its extended header (offset 12).
pub fn check_flash_image(path: &Path) -> Result<(), Error> {
    let invalid = || Error::FlashImage {
        path: path.display().to_string(),
    };
    let mut file = File::open(path).map_err(|_| invalid())?;
    let size = file.metadata().map_err(|_| invalid())?.len();
    if ![2u64, 4, 8, 16].iter().any(|mib| size == mib << 20) {
        return Err(invalid());
    }
    let mut header = [0u8; 16];
    file.read_exact(&mut header).map_err(|_| invalid())?;
    let chip_id = u16::from_le_bytes([header[12], header[13]]);
    if header[0] != 0xE9 || chip_id != 9 {
        return Err(invalid());
    }
    Ok(())
}

#[derive(Debug)]
pub struct Qemu {
    child: LineChild,
}

impl Qemu {
    /// Starts QEMU with the flash image `firmware` and waits for `ready`.
    pub fn start(firmware: &Path) -> Result<Self, Error> {
        require_files("esp32s3", "esp32", &[Path::new(PROGRAM)])?;
        // Local checks first: no ROM download for an invalid firmware.
        check_flash_image(firmware)?;
        // ROM: from the QEMU build, ESP32S3_ROM_PATH, the cache or a download
        // (emu#018 R10); the package does not ship it.
        let bios = crate::paths::resolve(BIOS_DIR);
        let rom = crate::rom::rom_dir(&crate::rom::RomSource {
            env: std::env::var_os(crate::rom::ROM_ENV).map(std::path::PathBuf::from),
            build_dir: Some(bios.clone()),
            cache: crate::paths::cache_dir(),
            sha256: crate::rom::ROM_SHA256,
            download: &crate::rom::curl_download,
        })?;
        let drive = format!("file={},if=mtd,format=raw", firmware.display());
        let icount = format!("shift={ICOUNT_SHIFT},sleep=off,align=off");
        let rom = rom.to_string_lossy();
        let bios = bios.to_string_lossy();
        let args = [
            "-M",
            "esp32s3",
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
            // ROM folder first, then the QEMU data folder.
            "-L",
            &rom,
            "-L",
            &bios,
            "-drive",
            &drive,
            "-icount",
            &icount,
            "-object",
            "mspice-emu,id=mspice",
        ];
        Ok(Self {
            child: LineChild::start(WIRE, args, &PINS)?,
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
        PinCaps {
            output: true,
            input: UART_PINS.iter().any(|(_, rx)| *rx == pin),
            adc: false,
        }
    }

    fn uart_receiver(&self, pin: &str) -> bool {
        UART_PINS.iter().any(|(_, rx)| *rx == pin)
    }

    fn capabilities(&self) -> Vec<String> {
        vec!["pwm".to_string(), "uart".to_string()]
    }

    fn input_uart(&mut self, uart: &UartEvent) -> Result<(), Error> {
        let Some(index) = UART_PINS.iter().position(|(_, rx)| *rx == uart.pin) else {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pins_and_uart_names() {
        assert_eq!(gpio_name("2"), "GPIO2");
        assert_eq!(uart_tx_pin("0"), "GPIO43");
        assert_eq!(uart_tx_pin("1"), "GPIO17");
        assert_eq!(uart_tx_pin("2"), "U2TXD");
        assert!(PINS.contains(&"GPIO2") && !PINS.contains(&"GPIO22"));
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
}
