// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

use std::fmt;

use crate::SimTime;

/// Errors with stable codes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    UnknownTarget {
        id: String,
    },
    TargetPlanned {
        id: String,
    },
    UnknownPin {
        pin: String,
    },
    TimeBackwards {
        requested: SimTime,
        now: SimTime,
    },
    InvalidScript {
        line: usize,
        reason: String,
    },
    MissingFile {
        target: String,
        path: String,
        fetch: String,
    },
    CannotStart {
        program: String,
        reason: String,
    },
    /// `code`: `None` if ended by a signal.
    ExitedEarly {
        program: String,
        code: Option<i32>,
    },
    /// Exit after the handshake, e.g. guest crash (emu#006). `code`: `None`
    /// if ended by a signal.
    ExitedDuringRun {
        program: String,
        code: Option<i32>,
    },
    ConnectionLost,
    /// Target needs `--firmware`.
    NeedsFirmware {
        target: String,
    },
    /// Firmware missing, invalid or for another chip. `text` is the full
    /// message after the code.
    Firmware {
        text: String,
    },
    /// `EMU012` on every target (decision 2026-12-09-007 point 4).
    AdcUnmapped {
        channel: u32,
    },
    /// The emulator program reported an internal error.
    Emulator {
        text: String,
    },
    /// A device model in the emulator was built for another `mspice_emu.h`
    /// ABI (`bridge/include/mspice_emu.h`).
    AbiMismatch {
        text: String,
    },
    /// Not a flash image of the chip (emu#006; `esp32`: emu#021).
    /// `chip`: "ESP32-S3" or "ESP32".
    FlashImage {
        path: String,
        chip: &'static str,
    },
    /// STM32 firmware missing, not an ARM ELF or for another core
    /// (emu#007). `text` is the full message after the code.
    ArmFirmware {
        text: String,
    },
    /// Fetched Renode is not the pinned release (emu#007).
    RenodeVersion {
        found: String,
        pinned: String,
    },
    /// Target `rtl_verilator` (emu#008): options, clock or pins file wrong
    /// (`EMU006`, exit code 2). `text` is the full message after the code.
    RtlOptions {
        text: String,
    },
    /// Target `rtl_verilator` (emu#008): `EMU023` (no such port), `EMU024`
    /// (not a 1-bit in or out port), `EMU025` (design build failed),
    /// `EMU026` (`$finish`). `text` is the full message after the code.
    Rtl {
        code: &'static str,
        text: String,
    },
    /// An adapter offers a capability the endpoint does not implement
    /// (emu#016, decision 2026-12-11-016: `checkpoint`).
    CapabilityNotImplemented {
        capability: String,
    },
    /// ESP32-S3 (emu#023): strapping pins at the rising edge of `EN` give
    /// no valid boot mode. `text` is the full message after the code.
    Strapping {
        text: String,
    },
    /// Upload (emu#023): the ROM bootloader did not answer SYNC.
    UploadSync {
        ms: u64,
    },
    /// Upload (emu#023): image does not fit into the flash.
    ImageTooLarge {
        size: u64,
        flash: u64,
    },
    /// Upload (emu#023): a ROM command failed, timed out, or the MD5 of
    /// the written flash differs.
    Rom {
        step: &'static str,
        text: String,
    },
    /// Upload (emu#023): the image file cannot be read.
    UploadImage {
        path: String,
    },
    /// Upload (emu#023): serial port of the endpoint (connection,
    /// request).
    UploadPort {
        text: String,
    },
    /// Memory report (emu#022 R5): the app image does not fit its
    /// partition.
    AppTooLarge {
        size: u64,
        partition: String,
        capacity: u64,
    },
    /// No module of this name (emu#022 R1).
    UnknownModule {
        name: String,
    },
    /// The module has another chip than the target or firmware (emu#022).
    ModuleTarget {
        module: String,
        chip: &'static str,
        target: String,
    },
    /// The flash image is larger than the flash of the module (emu#022 R2).
    FlashTooLarge {
        path: String,
        size: u64,
        module: String,
        flash: u64,
    },
    /// Memory report (emu#022 R3): link map or partition table missing or
    /// invalid. `text` is the full message after the code.
    BuildFile {
        text: String,
    },
    /// Radio medium or Wi-Fi (emu#024, emu#025): `EMU060` to `EMU079`.
    /// `text` is the full message after the code.
    Radio {
        code: &'static str,
        text: String,
    },
}

impl From<crate::radio::RadioError> for Error {
    fn from(error: crate::radio::RadioError) -> Self {
        Self::Radio {
            code: error.code(),
            text: error.to_string(),
        }
    }
}

impl Error {
    /// Stable error code.
    pub const fn code(&self) -> &'static str {
        match self {
            Self::UnknownTarget { .. } => "EMU001",
            Self::TargetPlanned { .. } => "EMU002",
            Self::UnknownPin { .. } => "EMU003",
            Self::TimeBackwards { .. } => "EMU004",
            Self::InvalidScript { .. } => "EMU005",
            Self::MissingFile { .. } => "EMU008",
            Self::CannotStart { .. } => "EMU009",
            Self::ExitedEarly { .. } | Self::ExitedDuringRun { .. } => "EMU010",
            Self::ConnectionLost => "EMU027",
            Self::NeedsFirmware { .. } => "EMU006",
            Self::Firmware { .. } => "EMU011",
            Self::AdcUnmapped { .. } => "EMU012",
            Self::Emulator { .. } => "EMU015",
            Self::AbiMismatch { .. } => "EMU016",
            Self::FlashImage { .. } => "EMU018",
            Self::ArmFirmware { .. } => "EMU019",
            Self::RenodeVersion { .. } => "EMU020",
            Self::RtlOptions { .. } => "EMU006",
            Self::Rtl { code, .. } => code,
            Self::CapabilityNotImplemented { .. } => "EMU029",
            Self::Strapping { .. } => "EMU050",
            Self::UploadSync { .. } => "EMU051",
            Self::ImageTooLarge { .. } => "EMU052",
            Self::Rom { .. } => "EMU053",
            Self::UploadImage { .. } => "EMU054",
            Self::UploadPort { .. } => "EMU055",
            Self::AppTooLarge { .. } => "EMU040",
            Self::UnknownModule { .. } => "EMU041",
            Self::ModuleTarget { .. } => "EMU042",
            Self::FlashTooLarge { .. } => "EMU043",
            Self::BuildFile { .. } => "EMU044",
            Self::Radio { code, .. } => code,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownTarget { id } => write!(f, "unknown target '{id}'"),
            Self::TargetPlanned { id } => {
                write!(f, "target '{id}' is planned and cannot be started yet")
            }
            Self::UnknownPin { pin } => write!(f, "unknown pin '{pin}'"),
            Self::TimeBackwards { requested, now } => write!(
                f,
                "time goes backwards: requested {requested}, current time is {now}"
            ),
            Self::InvalidScript { line, reason } => {
                write!(f, "invalid script, line {line}: {reason}")
            }
            Self::MissingFile {
                target,
                path,
                fetch,
            } => write!(
                f,
                "target '{target}' needs '{path}'; run scripts/fetch-{fetch}.sh"
            ),
            Self::CannotStart { program, reason } => {
                write!(f, "cannot start '{program}': {reason}")
            }
            Self::ExitedEarly {
                program,
                code: Some(code),
            } => write!(
                f,
                "'{program}' exited with code {code} before the handshake"
            ),
            Self::ExitedEarly {
                program,
                code: None,
            } => write!(f, "'{program}' was ended by a signal before the handshake"),
            Self::ExitedDuringRun {
                program,
                code: Some(code),
            } => write!(f, "'{program}' exited with code {code} during the run"),
            Self::ExitedDuringRun {
                program,
                code: None,
            } => write!(f, "'{program}' was ended by a signal during the run"),
            Self::ConnectionLost => f.write_str("connection closed by the client without 'bye'"),
            Self::NeedsFirmware { target } => {
                write!(f, "target '{target}' needs '--firmware <file>'")
            }
            Self::Firmware { text }
            | Self::Emulator { text }
            | Self::AbiMismatch { text }
            | Self::Strapping { text }
            | Self::BuildFile { text } => f.write_str(text),
            Self::FlashImage { path, chip } => {
                write!(f, "firmware '{path}' is not a valid {chip} flash image")
            }
            Self::ArmFirmware { text }
            | Self::RtlOptions { text }
            | Self::Rtl { text, .. }
            | Self::Radio { text, .. } => f.write_str(text),
            Self::RenodeVersion { found, pinned } => write!(
                f,
                "Renode {found} found, {pinned} pinned; run scripts/fetch-stm32.sh"
            ),
            Self::UploadSync { ms } => {
                write!(f, "no sync from ROM bootloader within {ms} ms")
            }
            Self::ImageTooLarge { size, flash } => {
                write!(f, "image {size} bytes larger than flash {flash} bytes")
            }
            Self::Rom { step, text } => write!(f, "ROM bootloader, step '{step}': {text}"),
            Self::UploadImage { path } => write!(f, "cannot read image '{path}'"),
            Self::UploadPort { text } => write!(f, "serial port: {text}"),
            Self::AppTooLarge {
                size,
                partition,
                capacity,
            } => write!(
                f,
                "app image {size} bytes does not fit partition '{partition}' of {capacity} bytes"
            ),
            Self::UnknownModule { name } => {
                write!(f, "unknown module '{name}'; see 'mspice-emu modules'")
            }
            Self::ModuleTarget {
                module,
                chip,
                target,
            } => write!(
                f,
                "module '{module}' is for {chip}, not for target '{target}'"
            ),
            Self::FlashTooLarge {
                path,
                size,
                module,
                flash,
            } => write!(
                f,
                "flash image '{path}' has {size} bytes, more than the {flash} bytes flash of module '{module}'"
            ),
            Self::AdcUnmapped { channel } => {
                write!(f, "ADC channel {channel} has no mapped node")
            }
            Self::CapabilityNotImplemented { capability } => write!(
                f,
                "capability '{capability}' is offered but the endpoint does not implement it"
            ),
        }
    }
}

impl std::error::Error for Error {}
