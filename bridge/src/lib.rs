// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! Target list, adapter interface and scripted test microcontroller.
//!
//! No network protocol yet: MSpice task SIL-00 defines it first.

mod adapter;
mod error;
mod script;
mod scripted;
mod target;
mod types;
mod version;

pub use adapter::{Adapter, Stop};
pub use error::Error;
pub use script::Script;
pub use scripted::ScriptedMcu;
pub use target::{TARGETS, Target, find_target, start};
pub use types::{Level, PinEvent, SimTime};
pub use version::{EMU_VERSION, PROTOCOL_MAX, PROTOCOL_MIN, protocol_range, version_json};
