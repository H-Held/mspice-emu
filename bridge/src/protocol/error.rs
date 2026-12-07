// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

use std::fmt;

/// Protocol error codes of MSpice `docs/protocol/DRAFT.md` section 10.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Code {
    P0001,
    P0002,
    P0003,
    P0004,
    P0005,
    P0006,
    P0007,
    P0008,
    P0009,
    P0010,
    P0011,
    P0012,
    P0013,
}

impl Code {
    pub const ALL: [Self; 13] = [
        Self::P0001,
        Self::P0002,
        Self::P0003,
        Self::P0004,
        Self::P0005,
        Self::P0006,
        Self::P0007,
        Self::P0008,
        Self::P0009,
        Self::P0010,
        Self::P0011,
        Self::P0012,
        Self::P0013,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::P0001 => "P0001",
            Self::P0002 => "P0002",
            Self::P0003 => "P0003",
            Self::P0004 => "P0004",
            Self::P0005 => "P0005",
            Self::P0006 => "P0006",
            Self::P0007 => "P0007",
            Self::P0008 => "P0008",
            Self::P0009 => "P0009",
            Self::P0010 => "P0010",
            Self::P0011 => "P0011",
            Self::P0012 => "P0012",
            Self::P0013 => "P0013",
        }
    }

    pub fn parse(code: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|candidate| candidate.as_str() == code)
    }
}

impl fmt::Display for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One protocol error: code and exact text. Shown as `error <code>: <text>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProtocolError {
    pub code: Code,
    pub text: String,
}

impl ProtocolError {
    fn new(code: Code, text: String) -> Self {
        Self { code, text }
    }

    pub fn no_common_version(engine: (u64, u64), endpoint: (u64, u64)) -> Self {
        Self::new(
            Code::P0001,
            format!(
                "no common protocol version: engine supports {}..{}, endpoint supports {}..{}",
                engine.0, engine.1, endpoint.0, endpoint.1
            ),
        )
    }

    pub fn unknown_pin(pin: &str, target: &str) -> Self {
        Self::new(
            Code::P0002,
            format!("unknown pin '{pin}' for target '{target}'"),
        )
    }

    pub fn before_horizon(t: u64, start: u64) -> Self {
        Self::new(
            Code::P0003,
            format!("time {t} ps is before the start of the granted horizon {start} ps"),
        )
    }

    pub fn malformed(detail: impl Into<String>) -> Self {
        Self::new(Code::P0004, format!("malformed frame: {}", detail.into()))
    }

    pub fn oversized() -> Self {
        Self::new(
            Code::P0005,
            format!("frame exceeds the maximum of {MAX_FRAME} bytes"),
        )
    }

    /// `what`: `hello`, `complete frame`, `reply to '<type>'`, `close after bye`.
    pub fn timeout(what: &str, ms: u64) -> Self {
        Self::new(Code::P0006, format!("timeout: no {what} within {ms} ms"))
    }

    pub fn after_horizon(t: u64, until: u64) -> Self {
        Self::new(
            Code::P0007,
            format!("time {t} ps is after the end of the granted horizon {until} ps"),
        )
    }

    pub fn unexpected(message: &str, state: &str) -> Self {
        Self::new(
            Code::P0008,
            format!("unexpected message '{message}' in state '{state}'"),
        )
    }

    pub fn capability(message: &str, capability: &str) -> Self {
        Self::new(
            Code::P0009,
            format!("message '{message}' needs capability '{capability}', which was not agreed"),
        )
    }

    pub fn invalid(field: &str, message: &str, reason: impl fmt::Display) -> Self {
        Self::new(
            Code::P0010,
            format!("invalid value for '{field}' in '{message}': {reason}"),
        )
    }

    pub fn unknown_checkpoint(id: u64) -> Self {
        Self::new(Code::P0011, format!("unknown checkpoint {id}"))
    }

    pub fn unknown_target(target: &str) -> Self {
        Self::new(Code::P0012, format!("unknown target '{target}'"))
    }

    pub fn one_client() -> Self {
        Self::new(Code::P0013, "only one client at a time".to_string())
    }
}

impl fmt::Display for ProtocolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.text)
    }
}

impl std::error::Error for ProtocolError {}

/// Largest payload (CBOR) or line without `\n` (JSON), in bytes.
pub const MAX_FRAME: usize = 1_048_576;
