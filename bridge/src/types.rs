// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

use std::fmt;

/// Simulation time in picoseconds.
///
/// Picoseconds, because one 16 MHz AVR cycle (62.5 ns) must be exact.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct SimTime(u64);

impl SimTime {
    pub const fn from_ps(ps: u64) -> Self {
        Self(ps)
    }

    pub const fn as_ps(self) -> u64 {
        self.0
    }
}

impl fmt::Display for SimTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ps", self.0)
    }
}

/// Digital pin level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Low,
    High,
}

impl fmt::Display for Level {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Low => "low",
            Self::High => "high",
        })
    }
}

/// Level change of one output pin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PinEvent {
    pub time: SimTime,
    pub pin: String,
    pub level: Level,
}
