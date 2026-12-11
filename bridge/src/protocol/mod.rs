// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! Draft co-simulation protocol, version 0 (MSpice `docs/protocol/DRAFT.md`).
//! The draft wins on every conflict with this code.

mod endpoint;
mod error;
mod frame;
pub mod item;
mod message;

pub use endpoint::{Endpoint, Failure, NOT_IMPLEMENTED, Outcome, State};
pub use error::{Code, MAX_FRAME, ProtocolError};
pub use frame::{Encoding, FrameBuffer, decode, encode};
pub use message::{
    ByeReason, Hello, MAX_TIME, MESSAGE_TYPES, Message, Mode, PinInfo, PinMapping, Pinmap,
    Polarity, Power, Pwm, Role, StopReason, TargetInfo, Uart,
};
