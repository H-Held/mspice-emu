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
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use crate::child::require_files;
use crate::line_child::{LineChild, Wire};
use crate::mem::{RunReport, Watch};
use crate::module::{Module, PsramMode};
use crate::radio::{AccessPoint, RadioConfig, RadioError};
use crate::wifi::World;
use crate::{Adapter, Error, Level, PinCaps, SimTime, Stop, UartEvent};

/// QEMU built by `scripts/build-qemu.sh`, relative to the repository root.
pub const PROGRAM: &str = "downloads/esp32/qemu/bin/qemu-system-xtensa";
/// ESP32-S3 ROM image, part of the QEMU source (`pc-bios/`).
pub const ROM: &str = "downloads/esp32/qemu/share/qemu/esp32s3_rev0_rom.bin";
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
    /// The GPIO model reports the UART pins of the GPIO matrix (emu#040):
    /// TX bytes carry their pins, RX bytes go by pin (`rx` line).
    uart_routing: bool,
    /// Pins without an output driver.
    input_only: &'static [&'static str],
    /// Inputs latched at the rising edge of `EN` (emu#023); empty: no `EN`.
    strapping: &'static [&'static str],
    /// Files QEMU needs besides [`PROGRAM`].
    roms: &'static [&'static str],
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
    uart_routing: true,
    input_only: &[],
    // emu#023 R1: GPIO0 and GPIO46 (boot mode), GPIO45 (VDD_SPI), GPIO3
    // (JTAG source).
    strapping: &["GPIO0", "GPIO3", "GPIO45", "GPIO46"],
    roms: &[ROM],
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
    uart_routing: false,
    input_only: &["GPIO34", "GPIO35", "GPIO36", "GPIO37", "GPIO38", "GPIO39"],
    // No `EN` and strapping inputs on the ESP32 machine (emu#023 is ESP32-S3).
    strapping: &[],
    roms: &ESP32_ROMS,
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

/// Flash image padded with `0xFF` to the module's flash size; removed
/// when dropped (after QEMU ended: field order in [`Qemu`]).
#[derive(Debug)]
struct FlashCopy(PathBuf);

impl Drop for FlashCopy {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Flash file for QEMU: `firmware` itself, or a copy padded to the flash
/// size of `module` (emu#022 R2). `EMU043` if the image is larger.
fn module_flash(
    firmware: &Path,
    module: Option<&Module>,
) -> Result<(PathBuf, Option<FlashCopy>), Error> {
    let Some(module) = module else {
        return Ok((firmware.to_path_buf(), None));
    };
    let mut data = std::fs::read(firmware).map_err(|error| Error::CannotStart {
        program: PROGRAM.to_string(),
        reason: format!("cannot read '{}': {error}", firmware.display()),
    })?;
    let flash = module.flash_bytes();
    let size = data.len() as u64;
    if size > flash {
        return Err(Error::FlashTooLarge {
            path: firmware.display().to_string(),
            size,
            module: module.name.clone(),
            flash,
        });
    }
    if size == flash {
        return Ok((firmware.to_path_buf(), None));
    }
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let path =
        std::env::temp_dir().join(format!("mspice-emu-flash-{}-{n}.bin", std::process::id()));
    data.resize(flash as usize, 0xFF);
    let copy = FlashCopy(path.clone());
    File::create(&path)
        .and_then(|mut file| file.write_all(&data))
        .map_err(|error| Error::CannotStart {
            program: PROGRAM.to_string(),
            reason: format!("cannot write '{}': {error}", path.display()),
        })?;
    Ok((path, Some(copy)))
}

/// QEMU arguments for the PSRAM of `module` (emu#022 R2): `-m` with the
/// size (none: no PSRAM, as without a module), octal PSRAM on the SPI bus
/// with `is_octal`.
fn psram_args(module: Option<&Module>) -> Vec<String> {
    let Some(module) = module else {
        return Vec::new();
    };
    match (module.emulated_psram_mib(), module.psram_mode) {
        (0, _) | (_, PsramMode::None) => Vec::new(),
        (mib, mode) => {
            let mut args = vec!["-m".to_string(), format!("{mib}M")];
            if mode == PsramMode::Octal {
                args.extend(["-global".to_string(), "ssi_psram.is_octal=true".to_string()]);
            }
            args
        }
    }
}

/// Wi-Fi of one QEMU endpoint on the simulated medium (emu#025): the
/// world with this endpoint's radio node, the simulated access points and
/// idle other nodes.
pub struct Wifi {
    world: World,
    node: String,
}

impl std::fmt::Debug for Wifi {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Wifi").field("node", &self.node).finish()
    }
}

fn radio_options(text: String) -> Error {
    Error::Radio {
        code: "EMU072",
        text,
    }
}

impl Wifi {
    /// Reads `[radio]` and `[[radio.ap]]` of the co-simulation file
    /// `path`. `node`: radio node of this endpoint; `None`: the only
    /// `[[radio.node]]`.
    pub fn load(path: &Path, node: Option<&str>) -> Result<Self, Error> {
        let text = std::fs::read_to_string(path).map_err(|error| RadioError::Read {
            path: path.display().to_string(),
            reason: error.to_string(),
        })?;
        let config = RadioConfig::parse(&text)?.unwrap_or_default();
        let aps = AccessPoint::parse(&text)?;
        let node = match node {
            Some(node) => node.to_string(),
            None => match config.nodes.as_slice() {
                [only] => only.id.clone(),
                nodes => {
                    return Err(radio_options(format!(
                        "'{}' has {} radio nodes; choose one with '--radio-node <id>'",
                        path.display(),
                        nodes.len()
                    )));
                }
            },
        };
        let world = World::new(config, aps, &[node.as_str()])?;
        let mut wifi = Self { world, node };
        wifi.warn();
        Ok(wifi)
    }

    fn warn(&mut self) {
        for (code, text) in self.world.take_warnings() {
            eprintln!("warning {code}: {text}");
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(text.get(at..at + 2)?, 16).ok())
        .collect()
}

#[derive(Debug)]
pub struct Qemu {
    chip: &'static Chip,
    child: LineChild,
    /// Dropped after `child`: QEMU has ended then.
    _flash: Option<FlashCopy>,
    module: Option<&'static Module>,
    watch: Watch,
    wifi: Option<Wifi>,
}

impl Qemu {
    /// Starts QEMU for `chip` with the flash image `firmware` and waits for
    /// `ready`. `module`: flash and PSRAM size (emu#022); `None`: flash of
    /// the image size, no PSRAM. With `wifi` the device `mspice-wifi` is
    /// added and its messages run through the Wi-Fi world (emu#025).
    pub fn start(
        chip: &'static Chip,
        firmware: &Path,
        module: Option<&'static Module>,
        wifi: Option<Wifi>,
    ) -> Result<Self, Error> {
        let files: Vec<&Path> = std::iter::once(PROGRAM)
            .chain(chip.roms.iter().copied())
            .map(Path::new)
            .collect();
        require_files(chip.id, "esp32", &files)?;
        check_flash_image(chip, firmware)?;
        if let Some(module) = module {
            crate::module::check_module_target(module, chip.id)?;
        }
        let (flash, flash_copy) = module_flash(firmware, module)?;
        // snapshot=on: flash writes of the guest (ROM download, NVS) stay in
        // QEMU and never change the firmware file (emu#023).
        let drive = format!("file={},if=mtd,format=raw,snapshot=on", flash.display());
        let psram = psram_args(module);
        let icount = format!("shift={ICOUNT_SHIFT},sleep=off,align=off");
        let mut args = vec![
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
            "/dev/null",
        ];
        for dir in chip.data_dirs {
            args.extend(["-L", dir]);
        }
        let object = if wifi.is_some() {
            "mspice-emu,id=mspice,wifi=on"
        } else {
            "mspice-emu,id=mspice"
        };
        args.extend(["-drive", &drive, "-icount", &icount, "-object", object]);
        args.extend(psram.iter().map(String::as_str));
        let wire = Wire {
            program: PROGRAM,
            unit_ps: 1,
            pin_name: gpio_name,
            uart_pin: chip.uart_tx_pin,
        };
        Ok(Self {
            chip,
            child: LineChild::start(wire, args, chip.pins)?,
            _flash: flash_copy,
            module,
            watch: Watch::default(),
            wifi,
        })
    }

    /// `advance` with Wi-Fi: QEMU stops at every time the world needs;
    /// firmware messages go to the world, its events back as pending
    /// `wifi` inputs at their time.
    fn advance_wifi(&mut self, until: SimTime) -> Result<Stop, Error> {
        loop {
            let Some(wifi) = &mut self.wifi else {
                return self.child.advance(until);
            };
            let now = self.child.now().as_ps();
            let target = match wifi.world.next_event() {
                Some(t) if t < until.as_ps() => SimTime::from_ps(t.max(now + 1)),
                _ => until,
            };
            let stop = self.child.advance(target)?;
            let reached = self.child.now().as_ps();
            for (time, text) in self.child.take_wifi() {
                match unhex(&text) {
                    Some(bytes) => wifi.world.command(&wifi.node, time, &bytes)?,
                    None => eprintln!("warning EMU071: wifi line from QEMU is no hex: '{text}'"),
                }
            }
            wifi.world.run_until(reached.max(wifi.world.now()))?;
            wifi.warn();
            let mut lines = Vec::new();
            for output in wifi.world.take_events() {
                if output.node == wifi.node {
                    let time = output.time_ps.max(reached);
                    lines.push(format!("wifi {time} {}", hex(&output.event.encode())));
                }
            }
            for line in lines {
                self.child.send(&line)?;
            }
            match stop {
                Stop::Reached(_) if reached < until.as_ps() => {}
                other => return Ok(other),
            }
        }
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
        let stop = if self.wifi.is_some() {
            self.advance_wifi(until)?
        } else {
            self.child.advance(until)?
        };
        // UART0 TX: `mspice_mem` report lines (emu#022 R4).
        if let Stop::Uart(uart) = &stop
            && self
                .chip
                .uart_pins
                .first()
                .is_some_and(|(tx, _)| *tx == uart.pin)
        {
            self.watch.feed(&uart.data);
        }
        Ok(stop)
    }

    fn caps(&self, pin: &str) -> PinCaps {
        pin_caps(self.chip, pin)
    }

    fn run_report(&self) -> Option<RunReport> {
        Some(self.watch.report(self.module))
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
        uart_receiver(self.chip, pin)
    }

    fn capabilities(&self) -> Vec<String> {
        vec!["pwm".to_string(), "uart".to_string()]
    }

    fn input_uart(&mut self, uart: &UartEvent) -> Result<(), Error> {
        let frame_ps = frame_bits(&uart.format) * 1_000_000_000_000 / uart.baud.max(1);
        if self.chip.uart_routing {
            // emu#040: QEMU picks the UART that listens on the pin at the
            // byte's time (EMU013 once per pin if none does).
            let Some(gpio) = gpio_number(&uart.pin) else {
                return Ok(());
            };
            for (offset, byte) in uart.data.iter().enumerate() {
                let time = uart.time.as_ps() + offset as u64 * frame_ps;
                self.child.send(&format!("rx {time} {gpio} {byte}"))?;
            }
            return Ok(());
        }
        let Some(index) = self
            .chip
            .uart_pins
            .iter()
            .position(|(_, rx)| *rx == uart.pin)
        else {
            return Ok(());
        };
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

/// GPIO number of `GPIO<n>`.
fn gpio_number(pin: &str) -> Option<u32> {
    pin.strip_prefix("GPIO")?.parse().ok()
}

/// A `uart` input on `pin` may reach a UART: with matrix routing every
/// GPIO (the firmware picks the pin at run time), else the default RX pins.
fn uart_receiver(chip: &Chip, pin: &str) -> bool {
    if chip.uart_routing {
        gpio_number(pin).is_some()
    } else {
        chip.uart_pins.iter().any(|(_, rx)| *rx == pin)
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
    fn uart_receivers_follow_the_routing() {
        // emu#040: ESP32-S3 routes UART RX through the GPIO matrix, any
        // GPIO may receive; the ESP32 keeps its default RX pins.
        for pin in ["GPIO44", "GPIO18", "GPIO46", "GPIO3", "GPIO2"] {
            assert!(uart_receiver(&ESP32S3, pin), "{pin}");
        }
        for pin in ["EN", "GPIO", "GPIOx", "U2RXD"] {
            assert!(!uart_receiver(&ESP32S3, pin), "{pin}");
        }
        assert!(uart_receiver(&ESP32, "GPIO3"));
        assert!(!uart_receiver(&ESP32, "GPIO46"));
        assert_eq!(gpio_number("GPIO46"), Some(46));
        assert_eq!(gpio_number("EN"), None);
    }

    #[test]
    fn module_sets_flash_and_psram() {
        // emu#022 R2: no module: image as it is, no PSRAM.
        let module = |name| crate::module::find_module(name).unwrap();
        assert!(psram_args(None).is_empty());
        assert!(psram_args(Some(module("esp32-s3-wroom-1-n8"))).is_empty());
        assert_eq!(
            psram_args(Some(module("esp32-s3-wroom-1-n8r2"))),
            ["-m", "2M"]
        );
        assert_eq!(
            psram_args(Some(module("esp32-s3-wroom-1-n8r8"))),
            ["-m", "8M", "-global", "ssi_psram.is_octal=true"]
        );
        // ESP32: QEMU's machine has at most 4 MiB.
        assert_eq!(
            psram_args(Some(module("esp32-wrover-e-n4r8"))),
            ["-m", "4M"]
        );

        let dir =
            std::env::temp_dir().join(format!("mspice-emu-flash-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let image = dir.join("four.bin");
        std::fs::write(&image, vec![0xE9u8; 4 << 20]).unwrap();
        let (path, copy) = module_flash(&image, None).unwrap();
        assert_eq!((path.as_path(), copy.is_none()), (image.as_path(), true));
        let (path, copy) = module_flash(&image, Some(module("esp32-s3-wroom-1-n4"))).unwrap();
        assert_eq!((path.as_path(), copy.is_none()), (image.as_path(), true));
        let (path, copy) = module_flash(&image, Some(module("esp32-s3-wroom-1-n8"))).unwrap();
        let padded = std::fs::read(&path).unwrap();
        assert_eq!(padded.len(), 8 << 20);
        assert!(padded[..4 << 20].iter().all(|b| *b == 0xE9));
        assert!(padded[4 << 20..].iter().all(|b| *b == 0xFF));
        drop(copy);
        assert!(!path.exists(), "padded copy left over");
        // Negative: 16 MiB image, 8 MiB module.
        let big = dir.join("sixteen.bin");
        std::fs::write(&big, vec![0u8; 16 << 20]).unwrap();
        let error = module_flash(&big, Some(module("esp32-s3-wroom-1-n8"))).unwrap_err();
        assert_eq!(error.code(), "EMU043");
        assert_eq!(
            error.to_string(),
            format!(
                "flash image '{}' has 16777216 bytes, more than the 8388608 bytes flash of module 'esp32-s3-wroom-1-n8'",
                big.display()
            )
        );
        std::fs::remove_dir_all(&dir).unwrap();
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
