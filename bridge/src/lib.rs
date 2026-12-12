// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! Target list, adapter interface, scripted test microcontroller, simavr
//! adapter (`atmega328p`) and the endpoint of the draft co-simulation
//! protocol (MSpice `docs/protocol/DRAFT.md`, protocol version 0) with its
//! session and transports (TCP, Unix socket, named pipe). Simulated 2.4 GHz
//! radio medium in `radio` (emu#024). ESP32 and ESP32-S3 modules and memory
//! reports in `module` and `mem` (emu#022).

mod adapter;
pub mod child;
mod error;
mod line_child;
pub mod mem;
pub mod module;
pub mod protocol;
mod qemu;
pub mod radio;
mod renode;
#[cfg(target_os = "linux")]
mod rtl;
mod script;
mod scripted;
pub mod session;
mod simavr;
mod target;
pub mod transport;
mod types;
pub mod upload;
mod version;

pub use adapter::{Adapter, Stop, Stopper};
pub use error::Error;
pub use script::Script;
pub use scripted::ScriptedMcu;
pub use target::{StartOptions, TARGETS, Target, find_target, start, start_with};
pub use types::{
    Level, PinCaps, PinEvent, PowerEvent, PwmEvent, SampleRequest, SimTime, UartEvent,
};
pub use version::{EMU_VERSION, PROTOCOL_MAX, PROTOCOL_MIN, protocol_range, version_json};
