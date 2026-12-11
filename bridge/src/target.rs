// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

use std::path::PathBuf;

use crate::qemu::{Chip as QemuChip, Qemu};
use crate::renode::{Chip, Renode};
use crate::simavr::Simavr;
use crate::{Adapter, Error, Script, ScriptedMcu};

type StartFn = fn(&StartOptions) -> Result<Box<dyn Adapter>, Error>;

/// Options for starting a target.
#[derive(Clone, Debug, Default)]
pub struct StartOptions {
    /// Firmware image (Intel HEX or ELF; ESP32, ESP32-S3: flash image;
    /// STM32: ELF). Needed by
    /// emulated targets, ignored by `scripted`.
    pub firmware: Option<PathBuf>,
    /// `rtl_verilator`: Verilog design (top module file).
    pub design: Option<PathBuf>,
    /// `rtl_verilator`: pins file (`in`, `out`, `clock` lines).
    pub pins: Option<PathBuf>,
    /// `rtl_verilator`: clock frequency in Hz.
    pub clock_hz: Option<u64>,
    /// `esp32s3`: port of the virtual USB-UART bridge (pins `DTR`, `RTS`,
    /// `mspice-emu upload`, emu#023). Set to non-blocking by the target.
    pub serial: Option<std::sync::Arc<std::net::TcpListener>>,
}

/// One microcontroller in the target list.
#[derive(Debug)]
pub struct Target {
    pub id: &'static str,
    pub name: &'static str,
    pub emulator: &'static str,
    start: Option<StartFn>,
    /// Downloaded or built files the target needs, relative to the
    /// repository root (the working folder).
    pub needs: &'static [&'static str],
    /// Script that provides `needs`: `scripts/fetch-<fetch>.sh`.
    pub fetch: &'static str,
    /// System programs the target needs in `PATH` (emu#018 R9).
    pub tools: &'static [&'static str],
}

impl Target {
    /// `false`: planned, cannot be started yet.
    pub const fn is_available(&self) -> bool {
        self.start.is_some()
    }

    /// `true` when every file in `needs` exists.
    pub fn is_built(&self) -> bool {
        self.needs
            .iter()
            .all(|file| crate::paths::resolve(file).is_file())
    }

    /// Programs of `tools` not found in the folders of `path_var` (`PATH`).
    pub fn missing_tools_in(&self, path_var: Option<&std::ffi::OsStr>) -> Vec<&'static str> {
        let dirs: Vec<PathBuf> = path_var
            .map(std::env::split_paths)
            .into_iter()
            .flatten()
            .collect();
        self.tools
            .iter()
            .copied()
            .filter(|tool| {
                let name = if cfg!(windows) {
                    format!("{tool}.exe")
                } else {
                    (*tool).to_string()
                };
                !dirs.iter().any(|dir| dir.join(&name).is_file())
            })
            .collect()
    }

    /// Programs of `tools` not found in `PATH`.
    pub fn missing_tools(&self) -> Vec<&'static str> {
        self.missing_tools_in(std::env::var_os("PATH").as_deref())
    }

    /// Status of `list-targets`: `available`, `not built`, `planned`, or
    /// `needs <programs>` when system programs are missing (emu#018 R9).
    pub fn status(&self) -> String {
        match (self.is_available(), self.is_built()) {
            (false, _) => "planned".to_string(),
            (true, false) => "not built".to_string(),
            (true, true) => {
                let missing = self.missing_tools();
                if missing.is_empty() {
                    "available".to_string()
                } else {
                    format!("needs {}", missing.join(", "))
                }
            }
        }
    }
}

/// All targets. New microcontroller: one entry here plus one adapter.
pub static TARGETS: &[Target] = &[
    Target {
        id: "scripted",
        name: "Scripted microcontroller",
        emulator: "built-in",
        start: Some(start_scripted),
        needs: &[],
        fetch: "",
        tools: &[],
    },
    Target {
        id: "esp32",
        name: "ESP32",
        emulator: "QEMU",
        start: Some(start_esp32),
        needs: &[
            crate::qemu::PROGRAM,
            crate::qemu::ESP32_ROMS[0],
            crate::qemu::ESP32_ROMS[1],
        ],
        tools: &[],
        fetch: "esp32",
    },
    Target {
        id: "esp32s3",
        name: "ESP32-S3",
        emulator: "QEMU",
        start: Some(start_esp32s3),
        needs: &[crate::qemu::PROGRAM],
        fetch: "esp32",
        tools: &[],
    },
    Target {
        id: "atmega328p",
        name: "ATmega328P",
        emulator: "simavr",
        start: Some(start_atmega328p),
        needs: &[crate::simavr::PROGRAM],
        fetch: "avr",
        tools: &[],
    },
    Target {
        id: "stm32f4",
        name: "STM32F4",
        emulator: "Renode",
        start: Some(start_stm32f4),
        needs: &[crate::renode::PROGRAM],
        fetch: "stm32",
        tools: &[],
    },
    Target {
        id: "stm32g0",
        name: "STM32G0",
        emulator: "Renode",
        start: Some(start_stm32g0),
        needs: &[crate::renode::PROGRAM],
        fetch: "stm32",
        tools: &[],
    },
    // emu#008 (E7). Available on Linux only; Windows and macOS: planned
    // (R8, decision 2026-12-09-008 point 3: only Linux is tested in CI).
    #[cfg(target_os = "linux")]
    Target {
        id: "rtl_verilator",
        name: "RTL design",
        emulator: "Verilator",
        start: Some(start_rtl),
        needs: &[crate::rtl::PROGRAM],
        fetch: "verilator",
        // Verilator's `bin/verilator` is a Perl script; it builds
        // `mspice-rtl` with make and the C++ compiler it was built with.
        tools: &["perl", "make", "g++"],
    },
    #[cfg(not(target_os = "linux"))]
    planned("rtl_verilator", "RTL design", "Verilator"),
];

const DEMO_SCRIPT: &str = "\
pin LED
pin TX
at 1000000 LED high
at 1500000 TX high
at 2000000 LED low
at 2000000 TX low
";

// Planned targets exist on Windows and macOS only (rtl_verilator, emu#008 R8).
#[cfg_attr(target_os = "linux", allow(dead_code))]
const fn planned(id: &'static str, name: &'static str, emulator: &'static str) -> Target {
    Target {
        id,
        name,
        emulator,
        start: None,
        needs: &[],
        fetch: "",
        tools: &[],
    }
}

fn start_scripted(options: &StartOptions) -> Result<Box<dyn Adapter>, Error> {
    no_serial(options, "scripted")?;
    Ok(Box::new(ScriptedMcu::new(Script::parse(DEMO_SCRIPT)?)))
}

/// `--serial` exists for `esp32s3` only.
fn no_serial(options: &StartOptions, target: &str) -> Result<(), Error> {
    if options.serial.is_some() {
        return Err(Error::UploadPort {
            text: format!("target '{target}' has no USB-UART bridge; '--serial' is for esp32s3"),
        });
    }
    Ok(())
}

fn start_atmega328p(options: &StartOptions) -> Result<Box<dyn Adapter>, Error> {
    no_serial(options, "atmega328p")?;
    let firmware = options
        .firmware
        .as_ref()
        .ok_or_else(|| Error::NeedsFirmware {
            target: "atmega328p".to_string(),
        })?;
    Ok(Box::new(Simavr::start(firmware)?))
}

fn start_qemu(chip: &'static QemuChip, options: &StartOptions) -> Result<Box<dyn Adapter>, Error> {
    let firmware = options
        .firmware
        .as_ref()
        .ok_or_else(|| Error::NeedsFirmware {
            target: chip.id.to_string(),
        })?;
    let qemu = Box::new(Qemu::start(chip, firmware)?);
    let Some(listener) = &options.serial else {
        return Ok(qemu);
    };
    let flash_size = std::fs::metadata(firmware)
        .map_err(|_| Error::FlashImage {
            path: firmware.display().to_string(),
            chip: chip.name,
        })?
        .len();
    listener
        .set_nonblocking(true)
        .map_err(|error| Error::UploadPort {
            text: error.to_string(),
        })?;
    Ok(Box::new(crate::upload::port::UsbUart::new(
        qemu,
        std::sync::Arc::clone(listener),
        flash_size,
    )))
}

/// `--serial` (USB-UART bridge, emu#023) is for esp32s3 only.
fn start_esp32(options: &StartOptions) -> Result<Box<dyn Adapter>, Error> {
    no_serial(options, "esp32")?;
    start_qemu(&crate::qemu::ESP32, options)
}

fn start_esp32s3(options: &StartOptions) -> Result<Box<dyn Adapter>, Error> {
    start_qemu(&crate::qemu::ESP32S3, options)
}

fn start_stm32(chip: Chip, options: &StartOptions) -> Result<Box<dyn Adapter>, Error> {
    no_serial(options, chip.id())?;
    let firmware = options
        .firmware
        .as_ref()
        .ok_or_else(|| Error::NeedsFirmware {
            target: chip.id().to_string(),
        })?;
    Ok(Box::new(Renode::start(chip, firmware)?))
}

#[cfg(target_os = "linux")]
fn start_rtl(options: &StartOptions) -> Result<Box<dyn Adapter>, Error> {
    no_serial(options, "rtl_verilator")?;
    let rtl = TARGETS.iter().find(|target| target.id == "rtl_verilator");
    if let Some(tool) = rtl.and_then(|target| target.missing_tools().first().copied()) {
        return Err(Error::CannotStart {
            program: tool.to_string(),
            reason: "not found in PATH; target 'rtl_verilator' needs perl, make and g++"
                .to_string(),
        });
    }
    let needs = |option: &str| Error::RtlOptions {
        text: format!("target 'rtl_verilator' needs '{option}'"),
    };
    let design = options
        .design
        .as_deref()
        .ok_or_else(|| needs("--design <file>"))?;
    let pins = options
        .pins
        .as_deref()
        .ok_or_else(|| needs("--pins <file>"))?;
    let clock_hz = options.clock_hz.ok_or_else(|| needs("--clock-hz <n>"))?;
    Ok(Box::new(crate::rtl::Rtl::start(&crate::rtl::RtlOptions {
        design,
        pins,
        clock_hz,
    })?))
}

fn start_stm32f4(options: &StartOptions) -> Result<Box<dyn Adapter>, Error> {
    start_stm32(Chip::F4, options)
}

fn start_stm32g0(options: &StartOptions) -> Result<Box<dyn Adapter>, Error> {
    start_stm32(Chip::G0, options)
}

/// Finds a target, also a planned one.
pub fn find_target(id: &str) -> Result<&'static Target, Error> {
    TARGETS
        .iter()
        .find(|target| target.id == id)
        .ok_or_else(|| Error::UnknownTarget { id: id.to_string() })
}

/// Starts an available target without options.
pub fn start(id: &str) -> Result<Box<dyn Adapter>, Error> {
    start_with(id, &StartOptions::default())
}

/// Starts an available target.
pub fn start_with(id: &str, options: &StartOptions) -> Result<Box<dyn Adapter>, Error> {
    match find_target(id)?.start {
        Some(start) => start(options),
        None => Err(Error::TargetPlanned { id: id.to_string() }),
    }
}
