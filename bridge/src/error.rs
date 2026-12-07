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
    ConnectionLost,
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
            Self::ExitedEarly { .. } => "EMU010",
            Self::ConnectionLost => "EMU027",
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
            Self::ConnectionLost => f.write_str("connection closed by the client without 'bye'"),
        }
    }
}

impl std::error::Error for Error {}
