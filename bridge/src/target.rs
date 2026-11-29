// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

use crate::{Adapter, Error, Script, ScriptedMcu};

type StartFn = fn() -> Result<Box<dyn Adapter>, Error>;

/// One microcontroller in the target list.
#[derive(Debug)]
pub struct Target {
    pub id: &'static str,
    pub name: &'static str,
    pub emulator: &'static str,
    start: Option<StartFn>,
}

impl Target {
    /// `false`: planned, cannot be started yet.
    pub const fn is_available(&self) -> bool {
        self.start.is_some()
    }
}

/// All targets. New microcontroller: one entry here plus one adapter.
pub static TARGETS: &[Target] = &[
    Target {
        id: "scripted",
        name: "Scripted microcontroller",
        emulator: "built-in",
        start: Some(start_scripted),
    },
    planned("esp32s3", "ESP32-S3", "QEMU"),
    planned("atmega328p", "ATmega328P", "simavr"),
    planned("stm32f4", "STM32F4", "Renode"),
    planned("stm32g0", "STM32G0", "Renode"),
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
    }
}

fn start_scripted() -> Result<Box<dyn Adapter>, Error> {
    Ok(Box::new(ScriptedMcu::new(Script::parse(DEMO_SCRIPT)?)))
}

/// Finds a target, also a planned one.
pub fn find_target(id: &str) -> Result<&'static Target, Error> {
    TARGETS
        .iter()
        .find(|target| target.id == id)
        .ok_or_else(|| Error::UnknownTarget { id: id.to_string() })
}

/// Starts an available target.
pub fn start(id: &str) -> Result<Box<dyn Adapter>, Error> {
    match find_target(id)?.start {
        Some(start) => start(),
        None => Err(Error::TargetPlanned { id: id.to_string() }),
    }
}
