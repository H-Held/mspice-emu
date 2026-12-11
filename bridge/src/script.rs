// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

use crate::{Error, Level, PinEvent, PowerEvent, SimTime};

/// Checked script of the test microcontroller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Script {
    pins: Vec<String>,
    events: Vec<PinEvent>,
    /// Power changes with the number of pin events before them in the
    /// script (order of equal times).
    powers: Vec<(usize, PowerEvent)>,
}

impl Script {
    /// Parses a script, one statement per line:
    ///
    /// ```text
    /// # comment
    /// pin <name>
    /// at <time in ps> <pin> <low|high>
    /// power <time in ps> <domain> <state> [clock_hz=<n>] [detail=<text>]
    /// ```
    ///
    /// A pin must be declared before use. Times must not go backwards.
    pub fn parse(text: &str) -> Result<Self, Error> {
        let mut script = Self {
            pins: Vec::new(),
            events: Vec::new(),
            powers: Vec::new(),
        };
        for (index, line) in text.lines().enumerate() {
            script
                .add_line(line)
                .map_err(|reason| Error::InvalidScript {
                    line: index + 1,
                    reason,
                })?;
        }
        Ok(script)
    }

    fn add_line(&mut self, line: &str) -> Result<(), String> {
        let words: Vec<&str> = line.split_whitespace().collect();
        match words.as_slice() {
            [] => Ok(()),
            [first, ..] if first.starts_with('#') => Ok(()),
            ["pin", name] => self.add_pin(name),
            ["pin", ..] => Err("expected 'pin <name>'".to_string()),
            ["at", time, pin, level] => self.add_event(time, pin, level),
            ["at", ..] => Err("expected 'at <time in ps> <pin> <low|high>'".to_string()),
            ["power", time, domain, state, options @ ..] if options.len() <= 2 => {
                self.add_power(time, domain, state, options)
            }
            ["power", ..] => Err(
                "expected 'power <time in ps> <domain> <state> [clock_hz=<n>] [detail=<text>]'"
                    .to_string(),
            ),
            [other, ..] => Err(format!("unknown statement '{other}'")),
        }
    }

    fn has_pin(&self, name: &str) -> bool {
        self.pins.iter().any(|pin| pin == name)
    }

    fn add_pin(&mut self, name: &str) -> Result<(), String> {
        if self.has_pin(name) {
            return Err(format!("duplicate pin '{name}'"));
        }
        self.pins.push(name.to_string());
        Ok(())
    }

    /// Time of a new statement: a number, not before the last one.
    fn next_time(&self, time: &str) -> Result<SimTime, String> {
        let time = time
            .parse()
            .map(SimTime::from_ps)
            .map_err(|_| format!("invalid time '{time}'"))?;
        let last = self
            .events
            .last()
            .map(|event| event.time)
            .into_iter()
            .chain(self.powers.last().map(|(_, power)| power.time))
            .max();
        if let Some(last) = last
            && time < last
        {
            return Err(format!("time goes backwards: {time} after {last}"));
        }
        Ok(time)
    }

    fn add_power(
        &mut self,
        time: &str,
        domain: &str,
        state: &str,
        options: &[&str],
    ) -> Result<(), String> {
        let time = self.next_time(time)?;
        for (name, text) in [("domain", domain), ("state", state)] {
            if text.len() > 32 {
                return Err(format!("{name} '{text}' is longer than 32 bytes"));
            }
        }
        let mut power = PowerEvent {
            time,
            domain: domain.to_string(),
            state: state.to_string(),
            clock_hz: None,
            detail: None,
        };
        for option in options {
            if let Some(value) = option.strip_prefix("clock_hz=")
                && power.clock_hz.is_none()
            {
                let clock = value
                    .parse()
                    .ok()
                    .filter(|clock| *clock > 0)
                    .ok_or_else(|| format!("invalid clock '{value}'"))?;
                power.clock_hz = Some(clock);
            } else if let Some(value) = option.strip_prefix("detail=")
                && power.detail.is_none()
                && value.len() <= 64
            {
                power.detail = Some(value.to_string());
            } else {
                return Err(format!("invalid option '{option}'"));
            }
        }
        self.powers.push((self.events.len(), power));
        Ok(())
    }

    fn add_event(&mut self, time: &str, pin: &str, level: &str) -> Result<(), String> {
        let time = self.next_time(time)?;
        if !self.has_pin(pin) {
            return Err(format!("unknown pin '{pin}'"));
        }
        let level = match level {
            "low" => Level::Low,
            "high" => Level::High,
            _ => return Err(format!("invalid level '{level}'")),
        };
        self.events.push(PinEvent {
            time,
            pin: pin.to_string(),
            level,
        });
        Ok(())
    }

    pub fn pins(&self) -> &[String] {
        &self.pins
    }

    pub fn events(&self) -> &[PinEvent] {
        &self.events
    }

    /// `power` statements in script order.
    pub fn powers(&self) -> impl Iterator<Item = &PowerEvent> {
        self.powers.iter().map(|(_, power)| power)
    }

    /// Power change `index` and the number of pin events before it.
    pub(crate) fn power(&self, index: usize) -> Option<(usize, &PowerEvent)> {
        self.powers
            .get(index)
            .map(|(before, power)| (*before, power))
    }
}
