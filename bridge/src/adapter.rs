// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

use crate::{Error, Level, PinEvent, SimTime};

/// Why [`Adapter::advance`] stopped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stop {
    /// The requested time was reached. No event is left up to this time.
    Reached(SimTime),
    /// An event came first. The current time is the event time.
    Event(PinEvent),
}

/// Common interface of all emulators. `Send`: a session runs in its own thread.
///
/// An error leaves the state unchanged.
pub trait Adapter: Send {
    /// Names of all pins.
    fn pins(&self) -> &[String];

    /// Current time.
    fn now(&self) -> SimTime;

    /// Current level of a pin.
    fn level(&self, pin: &str) -> Result<Level, Error>;

    /// Runs until `until` or until the first event, whichever comes first.
    ///
    /// An event exactly at `until` is reported before [`Stop::Reached`].
    fn advance(&mut self, until: SimTime) -> Result<Stop, Error>;
}
