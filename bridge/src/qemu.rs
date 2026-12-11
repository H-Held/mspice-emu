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
pub const PROGRAM: &str = "downloads/esp32/qemu/bin/qemu-system-xtensa";
/// ESP32-S3 ROM image, part of the QEMU source (`pc-bios/`).
pub const ROM: &str = "downloads/esp32/qemu/share/qemu/esp32s3_rev0_rom.bin";
const BIOS_DIR: &str = "downloads/esp32/qemu/share/qemu";
/// Virtual ns per instruction: 2^ICOUNT_SHIFT.
const ICOUNT_SHIFT: u32 = 2;

/// ESP32-S3 GPIOs (no GPIO22 to GPIO25 on this chip), then the chip enable
/// `EN` (CHIP_PU, input only, emu#023).
const PINS: [&str; 46] = [
    "GPIO0", "GPIO1", "GPIO2", "GPIO3", "GPIO4", "GPIO5", "GPIO6", "GPIO7", "GPIO8", "GPIO9",
    "GPIO10", "GPIO11", "GPIO12", "GPIO13", "GPIO14", "GPIO15", "GPIO16", "GPIO17", "GPIO18",
    "GPIO19", "GPIO20", "GPIO21", "GPIO26", "GPIO27", "GPIO28", "GPIO29", "GPIO30", "GPIO31",
    "GPIO32", "GPIO33", "GPIO34", "GPIO35", "GPIO36", "GPIO37", "GPIO38", "GPIO39", "GPIO40",
    "GPIO41", "GPIO42", "GPIO43", "GPIO44", "GPIO45", "GPIO46", "GPIO47", "GPIO48", "EN",
];

/// Inputs that the chip latches at the rising edge of `EN` (emu#023 R1):
/// GPIO0 and GPIO46 (boot mode), GPIO45 (VDD_SPI), GPIO3 (JTAG source).
const STRAPPING: [&str; 4] = ["GPIO0", "GPIO3", "GPIO45", "GPIO46"];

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
        require_files("esp32s3", "esp32", &[Path::new(PROGRAM), Path::new(ROM)])?;
        check_flash_image(firmware)?;
        // snapshot=on: flash writes of the guest (ROM download, NVS) stay in
        // QEMU and never change the firmware file (emu#023).
        let drive = format!("file={},if=mtd,format=raw,snapshot=on", firmware.display());
        let icount = format!("shift={ICOUNT_SHIFT},sleep=off,align=off");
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
            "/dev/null",
            "-L",
            BIOS_DIR,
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
        pin_caps(pin)
    }

    fn input_edge(&mut self, time: SimTime, pin: &str, level: Level) -> Result<(), Error> {
        let field = match pin {
            "EN" => "EN",
            _ if STRAPPING.contains(&pin) => &pin["GPIO".len()..],
            // UART RX pins: bytes come as `uart`, edges are not modelled.
            _ => return Ok(()),
        };
        let level = u8::from(level == Level::High);
        self.child
            .send(&format!("input {} {field} {level}", time.as_ps()))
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

/// `EN` is input only; strapping and UART RX pins are inputs too.
fn pin_caps(pin: &str) -> PinCaps {
    PinCaps {
        output: pin != "EN",
        input: pin == "EN"
            || STRAPPING.contains(&pin)
            || UART_PINS.iter().any(|(_, rx)| *rx == pin),
        adc: false,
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

    #[test]
    fn en_and_strapping_pins_are_inputs() {
        // emu#023 R1
        assert_eq!(PINS.last(), Some(&"EN"));
        let caps = |pin| {
            let caps = pin_caps(pin);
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
    }
}
