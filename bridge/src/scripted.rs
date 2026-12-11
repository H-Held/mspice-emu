// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

use crate::{Adapter, Error, Level, Script, SimTime, Stop};

/// Test microcontroller that plays a [`Script`]. All pins start low.
#[derive(Clone, Debug)]
pub struct ScriptedMcu {
    script: Script,
    now: SimTime,
    /// Number of events already reported.
    reported: usize,
    /// Number of power changes already reported.
    powered: usize,
}

impl ScriptedMcu {
    pub fn new(script: Script) -> Self {
        Self {
            script,
            now: SimTime::default(),
            reported: 0,
            powered: 0,
        }
    }
}

impl Adapter for ScriptedMcu {
    fn pins(&self) -> &[String] {
        self.script.pins()
    }

    fn now(&self) -> SimTime {
        self.now
    }

    fn level(&self, pin: &str) -> Result<Level, Error> {
        if !self.script.pins().iter().any(|name| name == pin) {
            return Err(Error::UnknownPin {
                pin: pin.to_string(),
            });
        }
        let last = self.script.events().iter().take(self.reported);
        Ok(last
            .rev()
            .find(|event| event.pin == pin)
            .map_or(Level::Low, |event| event.level))
    }

    fn capabilities(&self) -> Vec<String> {
        vec!["power".to_string()]
    }

    fn advance(&mut self, until: SimTime) -> Result<Stop, Error> {
        if until < self.now {
            return Err(Error::TimeBackwards {
                requested: until,
                now: self.now,
            });
        }
        // A power change comes first if it stands before the next pin event.
        if let Some((before, power)) = self.script.power(self.powered)
            && power.time <= until
            && (before <= self.reported
                || self
                    .script
                    .events()
                    .get(self.reported)
                    .is_none_or(|event| power.time < event.time))
        {
            self.now = power.time;
            self.powered += 1;
            return Ok(Stop::Power(power.clone()));
        }
        match self.script.events().get(self.reported) {
            Some(event) if event.time <= until => {
                self.now = event.time;
                self.reported += 1;
                Ok(Stop::Event(event.clone()))
            }
            _ => {
                self.now = until;
                Ok(Stop::Reached(until))
            }
        }
    }
}
