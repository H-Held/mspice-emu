// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

use std::path::{Path, PathBuf};

use crate::qemu::Qemu;
use crate::renode::{Chip, Renode};
use crate::simavr::Simavr;
use crate::{Adapter, Error, Script, ScriptedMcu};

type StartFn = fn(&StartOptions) -> Result<Box<dyn Adapter>, Error>;

/// Options for starting a target.
#[derive(Clone, Debug, Default)]
pub struct StartOptions {
    /// Firmware image (Intel HEX or ELF; ESP32-S3: flash image; STM32:
    /// ELF). Needed by
    /// emulated targets, ignored by `scripted`.
    pub firmware: Option<PathBuf>,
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
}

impl Target {
    /// `false`: planned, cannot be started yet.
    pub const fn is_available(&self) -> bool {
        self.start.is_some()
    }

    /// `true` when every file in `needs` exists.
    pub fn is_built(&self) -> bool {
        self.needs.iter().all(|file| Path::new(file).is_file())
    }

    /// Status word of `list-targets`: `available`, `not built` or `planned`.
    pub fn status(&self) -> &'static str {
        match (self.is_available(), self.is_built()) {
            (false, _) => "planned",
            (true, true) => "available",
            (true, false) => "not built",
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
    },
    Target {
        id: "esp32s3",
        name: "ESP32-S3",
        emulator: "QEMU",
        start: Some(start_esp32s3),
        needs: &[crate::qemu::PROGRAM, crate::qemu::ROM],
        fetch: "esp32",
    },
    Target {
        id: "atmega328p",
        name: "ATmega328P",
        emulator: "simavr",
        start: Some(start_atmega328p),
        needs: &[crate::simavr::PROGRAM],
        fetch: "avr",
    },
    Target {
        id: "stm32f4",
        name: "STM32F4",
        emulator: "Renode",
        start: Some(start_stm32f4),
        needs: &[crate::renode::PROGRAM],
        fetch: "stm32",
    },
    Target {
        id: "stm32g0",
        name: "STM32G0",
        emulator: "Renode",
        start: Some(start_stm32g0),
        needs: &[crate::renode::PROGRAM],
        fetch: "stm32",
    },
    // emu#008 (E7). Listed so that `EMU002` stays reachable.
    planned("rtl-verilator", "RTL design", "Verilator"),
];

const DEMO_SCRIPT: &str = "\
pin LED
pin TX
at 1000000 LED high
at 1500000 TX high
at 2000000 LED low
at 2000000 TX low
";

const fn planned(id: &'static str, name: &'static str, emulator: &'static str) -> Target {
    Target {
        id,
        name,
        emulator,
        start: None,
        needs: &[],
        fetch: "",
    }
}

fn start_scripted(_: &StartOptions) -> Result<Box<dyn Adapter>, Error> {
    Ok(Box::new(ScriptedMcu::new(Script::parse(DEMO_SCRIPT)?)))
}

fn start_atmega328p(options: &StartOptions) -> Result<Box<dyn Adapter>, Error> {
    let firmware = options
        .firmware
        .as_ref()
        .ok_or_else(|| Error::NeedsFirmware {
            target: "atmega328p".to_string(),
        })?;
    Ok(Box::new(Simavr::start(firmware)?))
}

fn start_esp32s3(options: &StartOptions) -> Result<Box<dyn Adapter>, Error> {
    let firmware = options
        .firmware
        .as_ref()
        .ok_or_else(|| Error::NeedsFirmware {
            target: "esp32s3".to_string(),
        })?;
    Ok(Box::new(Qemu::start(firmware)?))
}

fn start_stm32(chip: Chip, options: &StartOptions) -> Result<Box<dyn Adapter>, Error> {
    let firmware = options
        .firmware
        .as_ref()
        .ok_or_else(|| Error::NeedsFirmware {
            target: chip.id().to_string(),
        })?;
    Ok(Box::new(Renode::start(chip, firmware)?))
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
