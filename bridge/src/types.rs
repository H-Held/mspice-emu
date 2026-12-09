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

/// Bytes sent by a UART of the firmware.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UartEvent {
    /// Start bit of the first byte.
    pub time: SimTime,
    pub pin: String,
    /// Bit rate in bit/s, rounded to an integer.
    pub baud: u64,
    /// `8N1`, `8E1`, `8O1` or `8N2`.
    pub format: String,
    pub data: Vec<u8>,
}

/// An analog-to-digital conversion that needs the node voltage.
/// PWM on a pin from `time` on, until the next event on the pin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PwmEvent {
    /// Start of the first period.
    pub time: SimTime,
    /// Peripheral channel, for display (`ledc0`).
    pub channel: String,
    pub pin: String,
    pub period_ps: u64,
    /// Active time per period, 0 to `period_ps`.
    pub high_ps: u64,
    /// `true`: active = level high.
    pub active_high: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SampleRequest {
    pub time: SimTime,
    pub pin: String,
}

/// What a pin can be mapped as (`modes` in the protocol `hello`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PinCaps {
    pub output: bool,
    pub input: bool,
    pub adc: bool,
}
