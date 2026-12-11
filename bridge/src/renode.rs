// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! Targets `stm32f4` and `stm32g0` (emu#007): Renode runs headless as a
//! child process with the own platform files and models of `renode/`. The
//! endpoint `renode/MspiceEndpoint.cs` connects back over TCP (Renode's
//! stdin and stdout belong to its monitor) and speaks the line protocol of
//! [`crate::line_child`], times in ps.
//!
//! Time: Renode's virtual time; 16 MHz HSI, one instruction per cycle
//! (`PerformanceInMips: 16`). Every output stops the emulation thread until
//! the next `run`, so two runs give the same events.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::child::require_files;
use crate::line_child::{LineChild, Wire};
use crate::{Adapter, Error, Level, PinCaps, PowerEvent, SimTime, Stop, UartEvent};

/// Renode launcher of the portable release, relative to the repository root.
#[cfg(not(windows))]
pub const PROGRAM: &str = "downloads/renode/renode";
/// Renode launcher of the portable release, relative to the repository root.
#[cfg(windows)]
pub const PROGRAM: &str = "downloads/renode/renode.exe";
/// Holds the version of the fetched Renode (`"Renode/<version>"`).
const DEPS: &str = "downloads/renode/Renode.deps.json";
/// Pinned release (`scripts/fetch-stm32.sh`).
pub const RENODE_VERSION: &str = "1.17.1";
/// Own platform files, models and endpoint.
const RENODE_DIR: &str = "renode";
/// Renode compiles the models and starts .NET: allow a slow first start.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(120);

/// Reference voltage of the ADC (VDDA, VREF+), mV.
const VREF_MV: f64 = 3300.0;

/// One STM32 chip family.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chip {
    F4,
    G0,
}

impl Chip {
    pub const fn id(self) -> &'static str {
        match self {
            Self::F4 => "stm32f4",
            Self::G0 => "stm32g0",
        }
    }

    /// `Tag_CPU_arch` values of code for this core: v7-M and v7E-M
    /// (Cortex-M4), v6-M and v6S-M (Cortex-M0+).
    fn accepts_arch(self, arch: u64) -> bool {
        match self {
            Self::F4 => arch == 10 || arch == 13,
            Self::G0 => arch == 11 || arch == 12,
        }
    }

    /// ADC channel -> pin. F4: ADC1 IN0 to IN15 (DS8626 table 7). G0: IN0
    /// to IN11 (DS12232 table 12).
    fn adc_pins(self) -> &'static [&'static str] {
        match self {
            Self::F4 => &[
                "PA0", "PA1", "PA2", "PA3", "PA4", "PA5", "PA6", "PA7", "PB0", "PB1", "PC0", "PC1",
                "PC2", "PC3", "PC4", "PC5",
            ],
            Self::G0 => &[
                "PA0", "PA1", "PA2", "PA3", "PA4", "PA5", "PA6", "PA7", "PB0", "PB1", "PB2", "PB10",
            ],
        }
    }
}

/// Pins of ports A to D. Pins a chip does not bond out never change.
const PINS: [&str; 64] = [
    "PA0", "PA1", "PA2", "PA3", "PA4", "PA5", "PA6", "PA7", "PA8", "PA9", "PA10", "PA11", "PA12",
    "PA13", "PA14", "PA15", "PB0", "PB1", "PB2", "PB3", "PB4", "PB5", "PB6", "PB7", "PB8", "PB9",
    "PB10", "PB11", "PB12", "PB13", "PB14", "PB15", "PC0", "PC1", "PC2", "PC3", "PC4", "PC5",
    "PC6", "PC7", "PC8", "PC9", "PC10", "PC11", "PC12", "PC13", "PC14", "PC15", "PD0", "PD1",
    "PD2", "PD3", "PD4", "PD5", "PD6", "PD7", "PD8", "PD9", "PD10", "PD11", "PD12", "PD13", "PD14",
    "PD15",
];

/// (TX, RX) pins of USART1 and USART2, the same on both chips.
const UART_PINS: [(&str, &str); 2] = [("PA9", "PA10"), ("PA2", "PA3")];

const WIRE: Wire = Wire {
    program: PROGRAM,
    unit_ps: 1,
    pin_name: str::to_string,
    uart_pin: uart_tx_pin,
};

/// `uart` pin field (USART number 1 or 2) to the TX pin.
fn uart_tx_pin(field: &str) -> String {
    match field
        .parse::<usize>()
        .ok()
        .and_then(|number| number.checked_sub(1))
        .and_then(|index| UART_PINS.get(index))
    {
        Some((tx, _)) => (*tx).to_string(),
        None => format!("USART{field}_TX"),
    }
}

/// Version of the fetched Renode, from `Renode.deps.json`.
fn renode_version() -> Option<String> {
    let text = fs::read_to_string(DEPS).ok()?;
    let start = text.find("\"Renode/")? + "\"Renode/".len();
    let end = text[start..].find('"')? + start;
    Some(text[start..end].to_string())
}

/// `EMU020` unless the fetched Renode is the pinned release.
pub fn check_version(found: Option<String>) -> Result<(), Error> {
    match found {
        Some(version) if version == RENODE_VERSION => Ok(()),
        found => Err(Error::RenodeVersion {
            found: found.unwrap_or_else(|| "unknown version".to_string()),
            pinned: RENODE_VERSION.to_string(),
        }),
    }
}

/// Checks that `path` is a 32-bit little-endian ARM ELF built for `chip`
/// (`Tag_CPU_arch` in `.ARM.attributes`). `EMU019` otherwise.
pub fn check_firmware(path: &Path, chip: Chip) -> Result<(), Error> {
    let shown = path.display().to_string();
    let not_arm = || Error::ArmFirmware {
        text: format!("firmware '{shown}' not found or not an ARM ELF"),
    };
    let data = fs::read(path).map_err(|_| not_arm())?;
    let elf = Elf32::parse(&data).ok_or_else(not_arm)?;
    let arch = elf.section(".ARM.attributes").and_then(cpu_arch);
    match arch {
        Some(arch) if chip.accepts_arch(arch) => Ok(()),
        _ => Err(Error::ArmFirmware {
            text: format!("firmware '{shown}' is not for {}", chip.id()),
        }),
    }
}

/// Little-endian ELF32 with `e_machine` EM_ARM (40).
struct Elf32<'a> {
    data: &'a [u8],
    sections: usize,
    entry_size: usize,
    count: usize,
    names: usize,
}

impl<'a> Elf32<'a> {
    fn parse(data: &'a [u8]) -> Option<Self> {
        if data.get(..4)? != b"\x7fELF" || data.get(4)? != &1 || data.get(5)? != &1 {
            return None;
        }
        if u16_at(data, 18)? != 40 {
            return None;
        }
        let elf = Self {
            data,
            sections: u32_at(data, 32)? as usize,
            entry_size: u16_at(data, 46)? as usize,
            count: u16_at(data, 48)? as usize,
            names: u16_at(data, 50)? as usize,
        };
        (elf.entry_size >= 40).then_some(elf)
    }

    /// (name offset, file offset, size) of section `index`.
    fn header(&self, index: usize) -> Option<(usize, usize, usize)> {
        let base = self
            .sections
            .checked_add(index.checked_mul(self.entry_size)?)?;
        Some((
            u32_at(self.data, base)? as usize,
            u32_at(self.data, base + 16)? as usize,
            u32_at(self.data, base + 20)? as usize,
        ))
    }

    fn section(&self, wanted: &str) -> Option<&'a [u8]> {
        let (_, names_offset, names_size) = self.header(self.names)?;
        let names = self
            .data
            .get(names_offset..names_offset.checked_add(names_size)?)?;
        (0..self.count).find_map(|index| {
            let (name, offset, size) = self.header(index)?;
            let name = names.get(name..)?;
            let end = name.iter().position(|b| *b == 0)?;
            if &name[..end] != wanted.as_bytes() {
                return None;
            }
            self.data.get(offset..offset.checked_add(size)?)
        })
    }
}

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(data.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

fn uleb(data: &[u8], at: &mut usize) -> Option<u64> {
    let mut value = 0u64;
    for shift in (0..64).step_by(7) {
        let byte = *data.get(*at)?;
        *at += 1;
        value |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Some(value);
        }
    }
    None
}

/// `Tag_CPU_arch` (6) of the file attributes of the "aeabi" subsection
/// (ARM IHI 0045, "Addenda to the ARM ABI", section 2).
fn cpu_arch(section: &[u8]) -> Option<u64> {
    if section.first()? != &b'A' {
        return None;
    }
    let mut at = 1;
    while at < section.len() {
        let length = u32_at(section, at)? as usize;
        let sub = section.get(at..at.checked_add(length)?)?;
        at += length.max(1);
        let vendor_end = sub.get(4..)?.iter().position(|b| *b == 0)? + 4;
        if &sub[4..vendor_end] != b"aeabi" {
            continue;
        }
        let mut pos = vendor_end + 1;
        while pos < sub.len() {
            let start = pos;
            let tag = uleb(sub, &mut pos)?;
            let size = u32_at(sub, pos)? as usize;
            pos += 4;
            let end = start.checked_add(size)?.min(sub.len());
            if tag == 1 {
                return file_attribute(sub.get(pos..end)?, 6);
            }
            pos = end.max(pos);
        }
    }
    None
}

/// Integer attribute `wanted` in a file attribute list. Tags 4, 5, 67 and
/// odd tags above 32 carry strings, 32 (compatibility) both, the rest ULEB.
fn file_attribute(list: &[u8], wanted: u64) -> Option<u64> {
    let mut at = 0;
    while at < list.len() {
        let tag = uleb(list, &mut at)?;
        let is_string = matches!(tag, 4 | 5 | 67) || (tag > 32 && tag % 2 == 1);
        if tag == 32 {
            uleb(list, &mut at)?;
        }
        if is_string || tag == 32 {
            let end = list.get(at..)?.iter().position(|b| *b == 0)?;
            at += end + 1;
            continue;
        }
        let value = uleb(list, &mut at)?;
        if tag == wanted {
            return Some(value);
        }
    }
    None
}

/// 12-bit ADC code for `volts` at 3.3 V reference: `floor(V * 4096 / 3.3)`,
/// saturated to 0 and 4095.
fn adc_code(volts: f64) -> u32 {
    let code = (volts * 4096.0 / (VREF_MV / 1000.0)).floor();
    if code.is_nan() || code < 0.0 {
        0
    } else {
        code.min(4095.0) as u32
    }
}

/// Absolute path for a Renode argument (`@path`; Renode has its own working
/// folder for includes).
fn absolute(path: &Path) -> Result<PathBuf, Error> {
    std::path::absolute(path).map_err(|error| Error::CannotStart {
        program: PROGRAM.to_string(),
        reason: format!("{}: {error}", path.display()),
    })
}

#[derive(Debug)]
pub struct Renode {
    child: LineChild,
    chip: Chip,
}

impl Renode {
    /// Starts Renode with `firmware` (ELF) on `chip` and waits for `ready`.
    pub fn start(chip: Chip, firmware: &Path) -> Result<Self, Error> {
        require_files(chip.id(), "stm32", &[Path::new(PROGRAM)])?;
        check_version(renode_version())?;
        check_firmware(firmware, chip)?;
        let dir = absolute(Path::new(RENODE_DIR))?;
        let platform = dir.join(format!("{}.repl", chip.id()));
        let script = dir.join("mspice.resc");
        let firmware = absolute(firmware)?;
        let commands = move |port: u16| {
            let command = format!(
                "path add @{dir}; $platform=@{platform}; $firmware=@{firmware}; \
                 $port={port}; $chip=\"{chip}\"; i @{script}",
                dir = dir.display(),
                platform = platform.display(),
                firmware = firmware.display(),
                chip = chip.id(),
                script = script.display(),
            );
            vec![
                "--disable-gui".to_string(),
                "--console".to_string(),
                "--plain".to_string(),
                "-e".to_string(),
                command,
            ]
        };
        let mut child = LineChild::start_connecting(WIRE, commands, &PINS, CONNECT_TIMEOUT)?;
        // emu#028: HSI 16 MHz from reset; the endpoint reports the changes.
        child.report_first(PowerEvent::cpu(SimTime::default(), "run", Some(16_000_000)));
        Ok(Self { child, chip })
    }

    fn adc_channel(&self, pin: &str) -> Option<usize> {
        self.chip.adc_pins().iter().position(|name| *name == pin)
    }
}

impl Adapter for Renode {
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
            input: true,
            adc: self.adc_channel(pin).is_some(),
        }
    }

    fn uart_receiver(&self, pin: &str) -> bool {
        UART_PINS.iter().any(|(_, rx)| *rx == pin)
    }

    fn capabilities(&self) -> Vec<String> {
        vec![
            "power".to_string(),
            "sample".to_string(),
            "uart".to_string(),
        ]
    }

    fn map_adc(&mut self, pins: &[String]) -> Result<(), Error> {
        let mut line = "adc".to_string();
        for pin in pins {
            if let Some(channel) = self.adc_channel(pin) {
                line.push_str(&format!(" {channel}"));
            }
        }
        self.child.send(&line)
    }

    fn value(&mut self, volts: f64) -> Result<(), Error> {
        self.child.close_sample()?;
        self.child.send(&format!("value {}", adc_code(volts)))
    }

    fn input_edge(&mut self, time: SimTime, pin: &str, level: Level) -> Result<(), Error> {
        self.child.pin_index(pin)?;
        let level = u8::from(level == Level::High);
        self.child
            .send(&format!("pin {} {pin} {level}", time.as_ps()))
    }

    fn input_uart(&mut self, uart: &UartEvent) -> Result<(), Error> {
        let Some(index) = UART_PINS.iter().position(|(_, rx)| *rx == uart.pin) else {
            return Ok(());
        };
        let frame_ps = frame_bits(&uart.format) * 1_000_000_000_000 / uart.baud.max(1);
        for (offset, byte) in uart.data.iter().enumerate() {
            let time = uart.time.as_ps() + offset as u64 * frame_ps;
            self.child
                .send(&format!("uart {time} {} {byte}", index + 1))?;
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
    fn adc_codes_follow_floor_v_4096_over_3v3() {
        assert_eq!(adc_code(1.65), 2048);
        assert_eq!(adc_code(0.0), 0);
        assert_eq!(adc_code(3.3), 4095);
        assert_eq!(adc_code(3.6), 4095);
        assert_eq!(adc_code(-0.5), 0);
        assert_eq!(adc_code(f64::NAN), 0);
        // One LSB is 0.806 mV.
        assert_eq!(adc_code(0.000_805), 0);
        assert_eq!(adc_code(0.000_806), 1);
    }

    #[test]
    fn uart_numbers_name_their_tx_pins() {
        assert_eq!(uart_tx_pin("1"), "PA9");
        assert_eq!(uart_tx_pin("2"), "PA2");
        assert_eq!(uart_tx_pin("3"), "USART3_TX");
        assert_eq!(uart_tx_pin("0"), "USART0_TX");
        assert_eq!(frame_bits("8N1"), 10);
    }

    #[test]
    fn only_the_pinned_renode_version_is_accepted() {
        assert!(check_version(Some("1.17.1".to_string())).is_ok());
        let error = check_version(Some("1.16.0".to_string())).unwrap_err();
        assert_eq!(error.code(), "EMU020");
        assert_eq!(
            error.to_string(),
            "Renode 1.16.0 found, 1.17.1 pinned; run scripts/fetch-stm32.sh"
        );
        let error = check_version(None).unwrap_err();
        assert_eq!(
            error.to_string(),
            "Renode unknown version found, 1.17.1 pinned; run scripts/fetch-stm32.sh"
        );
    }

    /// ELF32 header plus `.shstrtab` and `.ARM.attributes` with
    /// `Tag_CPU_arch` = `arch`.
    fn elf(machine: u16, arch: Option<u8>) -> Vec<u8> {
        let names = b"\0.shstrtab\0.ARM.attributes\0";
        let attributes: Vec<u8> = match arch {
            Some(arch) => {
                // 'A', subsection: length, "aeabi\0", tag 1, size, tag 6 = arch.
                let file = [1u8, 7, 0, 0, 0, 6, arch];
                let mut sub = Vec::new();
                sub.extend_from_slice(&((4 + 6 + file.len()) as u32).to_le_bytes());
                sub.extend_from_slice(b"aeabi\0");
                sub.extend_from_slice(&file);
                let mut all = vec![b'A'];
                all.extend(sub);
                all
            }
            None => Vec::new(),
        };
        let mut data = vec![0u8; 52];
        data[..6].copy_from_slice(b"\x7fELF\x01\x01");
        data[18..20].copy_from_slice(&machine.to_le_bytes());
        let names_at = data.len();
        data.extend_from_slice(names);
        let attributes_at = data.len();
        data.extend_from_slice(&attributes);
        let sections = data.len();
        data[32..36].copy_from_slice(&(sections as u32).to_le_bytes());
        data[46..48].copy_from_slice(&40u16.to_le_bytes());
        data[48..50].copy_from_slice(&3u16.to_le_bytes());
        data[50..52].copy_from_slice(&1u16.to_le_bytes());
        let mut header = |name: u32, offset: usize, size: usize| {
            let mut entry = [0u8; 40];
            entry[..4].copy_from_slice(&name.to_le_bytes());
            entry[16..20].copy_from_slice(&(offset as u32).to_le_bytes());
            entry[20..24].copy_from_slice(&(size as u32).to_le_bytes());
            data.extend_from_slice(&entry);
        };
        header(0, 0, 0);
        header(1, names_at, names.len());
        header(11, attributes_at, attributes.len());
        data
    }

    fn check(bytes: &[u8], chip: Chip) -> Result<(), Error> {
        let dir = std::env::temp_dir().join(format!("mspice-renode-elf-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        // One file per call: the tests run in parallel.
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = dir.join(format!("{}-{n}.elf", chip.id()));
        fs::write(&path, bytes).unwrap();
        let result = check_firmware(&path, chip).map_err(|error| Error::ArmFirmware {
            text: error
                .to_string()
                .replace(&path.display().to_string(), "x.elf"),
        });
        let _ = fs::remove_file(&path);
        result
    }

    #[test]
    fn firmware_of_the_right_core_is_accepted() {
        assert!(check(&elf(40, Some(13)), Chip::F4).is_ok());
        assert!(check(&elf(40, Some(10)), Chip::F4).is_ok());
        assert!(check(&elf(40, Some(12)), Chip::G0).is_ok());
        assert!(check(&elf(40, Some(11)), Chip::G0).is_ok());
    }

    #[test]
    fn firmware_of_the_other_core_is_emu019() {
        let error = check(&elf(40, Some(12)), Chip::F4).unwrap_err();
        assert_eq!(error.to_string(), "firmware 'x.elf' is not for stm32f4");
        let error = check(&elf(40, Some(13)), Chip::G0).unwrap_err();
        assert_eq!(error.to_string(), "firmware 'x.elf' is not for stm32g0");
        // No attributes: the core is unknown.
        let error = check(&elf(40, None), Chip::G0).unwrap_err();
        assert_eq!(error.to_string(), "firmware 'x.elf' is not for stm32g0");
    }

    #[test]
    fn non_arm_files_are_emu019() {
        let error = check(&elf(83, Some(13)), Chip::F4).unwrap_err();
        assert_eq!(
            error.to_string(),
            "firmware 'x.elf' not found or not an ARM ELF"
        );
        let error = check(b"hello\n", Chip::F4).unwrap_err();
        assert_eq!(
            error.to_string(),
            "firmware 'x.elf' not found or not an ARM ELF"
        );
        let error = check_firmware(Path::new("nope.elf"), Chip::F4).unwrap_err();
        assert_eq!(error.code(), "EMU019");
        assert_eq!(
            error.to_string(),
            "firmware 'nope.elf' not found or not an ARM ELF"
        );
    }
}
