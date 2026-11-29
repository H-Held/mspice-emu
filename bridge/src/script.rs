// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

use crate::{Error, Level, PinEvent, SimTime};

/// Checked script of the test microcontroller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Script {
    pub(crate) pins: Vec<String>,
    pub(crate) events: Vec<PinEvent>,
}

impl Script {
    /// Parses a script, one statement per line:
    ///
    /// ```text
    /// # comment
    /// pin <name>
    /// at <time in ps> <pin> <low|high>
    /// ```
    ///
    /// A pin must be declared before use. Times must not go backwards.
    pub fn parse(text: &str) -> Result<Self, Error> {
        let mut script = Self {
            pins: Vec::new(),
            events: Vec::new(),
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

    fn add_event(&mut self, time: &str, pin: &str, level: &str) -> Result<(), String> {
        let time = time
            .parse()
            .map(SimTime::from_ps)
            .map_err(|_| format!("invalid time '{time}'"))?;
        if !self.has_pin(pin) {
            return Err(format!("unknown pin '{pin}'"));
        }
        let level = match level {
            "low" => Level::Low,
            "high" => Level::High,
            _ => return Err(format!("invalid level '{level}'")),
        };
        if let Some(last) = self.events.last()
            && time < last.time
        {
            return Err(format!("time goes backwards: {time} after {}", last.time));
        }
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
}
