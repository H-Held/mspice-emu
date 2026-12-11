// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! Simulated 2.4 GHz radio medium (emu#024). Frame level, no PHY bits.
//! Nodes send frames on Wi-Fi or BLE channels; the medium computes RSSI
//! (path loss, walls), collisions and interference, and delivers frames in
//! simulated time. Docs: `docs/radio.md`.

mod config;
mod medium;
mod physics;

use std::fmt;

pub use config::{
    Interferer, InterfererKind, Node, POSITION_LIMIT_M, RadioConfig, TX_POWER_MAX_DBM,
    TX_POWER_MIN_DBM, Wall,
};
pub use medium::{Delivery, FrameResult, Medium};
pub use physics::{Channel, ChannelKind};

/// Radio errors, codes `EMU060` to `EMU069`.
#[derive(Clone, Debug, PartialEq)]
pub enum RadioError {
    /// `EMU060`
    DuplicateNode { id: String },
    /// `EMU061`. `channel` as given, may be out of any range.
    InvalidChannel { channel: i64, kind: ChannelKind },
    /// `EMU062`. `index`: 1-based, file order of `[[radio.wall]]`.
    ZeroLengthWall { index: usize },
    /// `EMU063`
    TxPower { dbm: f64 },
    /// `EMU064`: syntax or value error in the `[radio]` config. `line`:
    /// 1-based line in the file, `None` for checks of the whole config.
    Config { line: Option<usize>, reason: String },
    /// `EMU065`
    UnknownNode { id: String },
    /// `EMU066`: a frame or an `advance` before the node's horizon, or a
    /// call of a closed node.
    Time { text: String },
    /// `EMU067`: a frame that cannot be sent.
    Frame { text: String },
    /// `EMU068`
    Trace { reason: String },
    /// `EMU069`
    Read { path: String, reason: String },
}

impl RadioError {
    /// Stable error code.
    pub const fn code(&self) -> &'static str {
        match self {
            Self::DuplicateNode { .. } => "EMU060",
            Self::InvalidChannel { .. } => "EMU061",
            Self::ZeroLengthWall { .. } => "EMU062",
            Self::TxPower { .. } => "EMU063",
            Self::Config { .. } => "EMU064",
            Self::UnknownNode { .. } => "EMU065",
            Self::Time { .. } => "EMU066",
            Self::Frame { .. } => "EMU067",
            Self::Trace { .. } => "EMU068",
            Self::Read { .. } => "EMU069",
        }
    }

    pub(crate) fn config(line: usize, reason: impl Into<String>) -> Self {
        Self::Config {
            line: Some(line),
            reason: reason.into(),
        }
    }

    pub(crate) fn value(reason: impl Into<String>) -> Self {
        Self::Config {
            line: None,
            reason: reason.into(),
        }
    }
}

impl fmt::Display for RadioError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateNode { id } => write!(f, "duplicate radio node '{id}'"),
            Self::InvalidChannel { channel, kind } => {
                write!(f, "invalid channel {channel} for {kind}")
            }
            Self::ZeroLengthWall { index } => write!(f, "wall {index} has zero length"),
            Self::TxPower { dbm } => write!(
                f,
                "tx power {dbm} dBm out of range {TX_POWER_MIN_DBM}..{TX_POWER_MAX_DBM} dBm"
            ),
            Self::Config {
                line: Some(line),
                reason,
            } => write!(f, "radio config line {line}: {reason}"),
            Self::Config { line: None, reason } => write!(f, "radio config: {reason}"),
            Self::UnknownNode { id } => write!(f, "unknown radio node '{id}'"),
            Self::Time { text } | Self::Frame { text } => f.write_str(text),
            Self::Trace { reason } => write!(f, "cannot write radio trace: {reason}"),
            Self::Read { path, reason } => write!(f, "cannot read '{path}': {reason}"),
        }
    }
}

impl std::error::Error for RadioError {}
