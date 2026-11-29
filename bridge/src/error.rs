// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

use std::fmt;

use crate::SimTime;

/// Errors with stable codes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    UnknownTarget { id: String },
    TargetPlanned { id: String },
    UnknownPin { pin: String },
    TimeBackwards { requested: SimTime, now: SimTime },
    InvalidScript { line: usize, reason: String },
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
        }
    }
}

impl std::error::Error for Error {}
