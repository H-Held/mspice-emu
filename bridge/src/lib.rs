// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! Target list, adapter interface, scripted test microcontroller and the
//! endpoint of the draft co-simulation protocol (MSpice
//! `docs/protocol/DRAFT.md`, protocol version 0).

mod adapter;
pub mod child;
mod error;
pub mod protocol;
mod script;
mod scripted;
pub mod session;
mod target;
pub mod transport;
mod types;
mod version;

pub use adapter::{Adapter, Stop};
pub use error::Error;
pub use script::Script;
pub use scripted::ScriptedMcu;
pub use target::{TARGETS, Target, find_target, start};
pub use types::{Level, PinEvent, SimTime};
pub use version::{EMU_VERSION, PROTOCOL_MAX, PROTOCOL_MIN, protocol_range, version_json};
