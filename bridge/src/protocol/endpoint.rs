// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! Endpoint side of the session rules (DRAFT.md sections 5 to 8), without
//! I/O. A rejected message changes nothing.

use super::error::ProtocolError;
use super::message::{ByeReason, Hello, Message, Mode, PinInfo, Role, StopReason, TargetInfo};
use crate::version::{EMU_VERSION, PROTOCOL_MAX, PROTOCOL_MIN};
use crate::{Adapter, Error, Level, SimTime, Stop};

/// Endpoint states (DRAFT.md section 8, endpoint view).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Connected,
    Ready,
    Idle,
    Closed,
}

impl State {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Connected => "connected",
            Self::Ready => "ready",
            Self::Idle => "idle",
            Self::Closed => "closed",
        }
    }
}

/// What the session does after a message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Send the replies, read on.
    Continue,
    /// Engine sent `bye` `done`: close at once.
    Done,
    /// Engine sent `bye` `error`: close at once.
    PeerError { code: String, text: String },
}

/// Why a message could not be handled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// Send `bye` with this error, then close.
    Protocol(ProtocolError),
    /// The emulator failed. Close without `bye`.
    Adapter(Error),
}

impl From<ProtocolError> for Failure {
    fn from(error: ProtocolError) -> Self {
        Self::Protocol(error)
    }
}

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        Self::Adapter(error)
    }
}

/// One pending input from the engine (`edge` or `uart` on an `in` pin).
#[derive(Clone, Debug)]
struct Input {
    t: u64,
}

pub struct Endpoint {
    target: TargetInfo,
    adapter: Box<dyn Adapter>,
    offered: Vec<String>,
    state: State,
    agreed: Vec<String>,
    timeout_ms: u64,
    t_acc: u64,
    mapped: Vec<(String, Mode)>,
    pending: Vec<Input>,
}

impl std::fmt::Debug for Endpoint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Endpoint")
            .field("target", &self.target.id)
            .field("state", &self.state)
            .field("t_acc", &self.t_acc)
            .finish_non_exhaustive()
    }
}

impl Endpoint {
    /// `capabilities`: what this endpoint offers in its `hello`.
    pub fn new(target: TargetInfo, adapter: Box<dyn Adapter>, capabilities: Vec<String>) -> Self {
        Self {
            target,
            adapter,
            offered: capabilities,
            state: State::Connected,
            agreed: Vec::new(),
            timeout_ms: 10_000,
            t_acc: 0,
            mapped: Vec::new(),
            pending: Vec::new(),
        }
    }

    /// Endpoint for a target of the target list: all pins `out`, no
    /// capability.
    pub fn for_target(id: &str) -> Result<Self, Error> {
        let target = crate::find_target(id)?;
        let adapter = crate::start(id)?;
        let info = TargetInfo {
            id: target.id.to_string(),
            name: target.name.to_string(),
            resolution_ps: 1,
            pins: adapter
                .pins()
                .iter()
                .map(|name| PinInfo {
                    name: name.clone(),
                    modes: vec![Mode::Out],
                })
                .collect(),
        };
        Ok(Self::new(info, adapter, Vec::new()))
    }

    pub const fn state(&self) -> State {
        self.state
    }

    /// Accepted time `t_acc` in ps.
    pub const fn accepted_time(&self) -> u64 {
        self.t_acc
    }

    /// `T_REPLY` of this connection from the engine `hello`.
    pub const fn timeout_ms(&self) -> u64 {
        self.timeout_ms
    }

    pub fn agreed_capabilities(&self) -> &[String] {
        &self.agreed
    }

    /// Marks the session closed (error sent, connection lost).
    pub const fn close(&mut self) {
        self.state = State::Closed;
    }

    /// Handles one decoded message from the engine. Returns the replies.
    pub fn handle(&mut self, message: Message) -> Result<(Vec<Message>, Outcome), Failure> {
        let name = message.type_name();
        let allowed = match self.state {
            State::Connected => matches!(message, Message::Hello(_) | Message::Bye(_)),
            State::Ready => matches!(message, Message::Pinmap(_) | Message::Bye(_)),
            State::Idle => matches!(
                message,
                Message::Advance { .. }
                    | Message::Edge { .. }
                    | Message::Uart(_)
                    | Message::Checkpoint { .. }
                    | Message::Restore { .. }
                    | Message::Bye(_)
            ),
            State::Closed => false,
        };
        if !allowed {
            return Err(ProtocolError::unexpected(name, self.state.as_str()).into());
        }
        if let Some(capability) = message.capability()
            && !self.agreed.iter().any(|cap| cap == capability)
        {
            return Err(ProtocolError::capability(name, capability).into());
        }
        match message {
            Message::Hello(hello) => self.hello(&hello),
            Message::Pinmap(pinmap) => {
                let target = pinmap.check(std::slice::from_ref(&self.target))?;
                let mapped = pinmap
                    .pins
                    .iter()
                    .map(|mapping| {
                        let mode = target
                            .pins
                            .iter()
                            .find(|pin| pin.name == mapping.pin)
                            .and_then(|pin| {
                                pin.modes
                                    .iter()
                                    .copied()
                                    .find(|mode| mode.as_str() == mapping.mode)
                            })
                            .unwrap_or(Mode::Out);
                        (mapping.pin.clone(), mode)
                    })
                    .collect();
                self.mapped = mapped;
                self.state = State::Idle;
                Ok((Vec::new(), Outcome::Continue))
            }
            Message::Edge { t, ref pin, .. } => {
                self.input(name, t, pin)?;
                Ok((Vec::new(), Outcome::Continue))
            }
            Message::Uart(ref uart) => {
                self.input(name, uart.t, &uart.pin)?;
                Ok((Vec::new(), Outcome::Continue))
            }
            Message::Advance { until } => self.advance(until),
            Message::Bye(reason) => {
                self.state = State::Closed;
                Ok((
                    Vec::new(),
                    match reason {
                        ByeReason::Done => Outcome::Done,
                        ByeReason::Error { code, text } => Outcome::PeerError { code, text },
                    },
                ))
            }
            // Checkpoint, restore: capability never offered, P0009 above.
            // Value: never allowed in an endpoint state without `sample`.
            other => Err(ProtocolError::unexpected(other.type_name(), self.state.as_str()).into()),
        }
    }

    fn hello(&mut self, engine: &Hello) -> Result<(Vec<Message>, Outcome), Failure> {
        let (engine_min, engine_max) = engine.protocol;
        let low = engine_min.max(u64::from(PROTOCOL_MIN));
        let high = engine_max.min(u64::from(PROTOCOL_MAX));
        if low > high {
            return Err(ProtocolError::no_common_version(
                engine.protocol,
                (u64::from(PROTOCOL_MIN), u64::from(PROTOCOL_MAX)),
            )
            .into());
        }
        self.agreed = self
            .offered
            .iter()
            .filter(|cap| engine.capabilities.contains(cap))
            .cloned()
            .collect();
        self.timeout_ms = engine.timeout_ms.unwrap_or(10_000);
        self.state = State::Ready;
        let reply = Hello {
            role: Role::Endpoint,
            protocol: (u64::from(PROTOCOL_MIN), u64::from(PROTOCOL_MAX)),
            software: ("mspice-emu".to_string(), EMU_VERSION.to_string()),
            capabilities: self.offered.clone(),
            timeout_ms: None,
            selected: Some(high),
            targets: Some(vec![self.target.clone()]),
        };
        Ok((vec![Message::Hello(reply)], Outcome::Continue))
    }

    fn mode_of(&self, pin: &str) -> Option<Mode> {
        self.mapped
            .iter()
            .find(|(name, _)| name == pin)
            .map(|(_, mode)| *mode)
    }

    fn input(&mut self, message: &str, t: u64, pin: &str) -> Result<(), ProtocolError> {
        match self.mode_of(pin) {
            None => return Err(ProtocolError::unknown_pin(pin, &self.target.id)),
            Some(Mode::In) => {}
            Some(mode) => {
                return Err(ProtocolError::invalid(
                    "pin",
                    message,
                    format!("pin '{pin}' is mapped as '{}'", mode.as_str()),
                ));
            }
        }
        if t < self.t_acc {
            return Err(ProtocolError::before_horizon(t, self.t_acc));
        }
        self.pending.push(Input { t });
        Ok(())
    }

    fn advance(&mut self, until: u64) -> Result<(Vec<Message>, Outcome), Failure> {
        if until <= self.t_acc {
            return Err(ProtocolError::invalid(
                "until",
                "advance",
                format!("must be greater than {}", self.t_acc),
            )
            .into());
        }
        if let Some(late) = self.pending.iter().find(|input| input.t > until) {
            return Err(ProtocolError::after_horizon(late.t, until).into());
        }
        let horizon = SimTime::from_ps(until);
        let mut events = Vec::new();
        let at = loop {
            match self.adapter.advance(horizon)? {
                Stop::Reached(_) => break until,
                Stop::Event(event) => {
                    if self.mode_of(&event.pin) != Some(Mode::Out) {
                        // Pin not mapped: not reported, no early stop.
                        continue;
                    }
                    let t_e = event.time;
                    events.push(edge(event.time.as_ps(), event.pin, event.level));
                    // Every further event at the same time.
                    while let Stop::Event(next) = self.adapter.advance(t_e)? {
                        if self.mode_of(&next.pin) == Some(Mode::Out) {
                            events.push(edge(next.time.as_ps(), next.pin, next.level));
                        }
                    }
                    break t_e.as_ps();
                }
            }
        };
        let reason = if events.is_empty() {
            StopReason::Horizon
        } else {
            StopReason::Event
        };
        // Inputs up to `at` are applied (the scripted target has no input
        // pins); later ones are speculative and discarded.
        self.pending.clear();
        self.t_acc = at;
        events.push(Message::Stopped { at, reason });
        Ok((events, Outcome::Continue))
    }
}

fn edge(t: u64, pin: String, level: Level) -> Message {
    Message::Edge {
        t,
        pin,
        level: match level {
            Level::Low => 0,
            Level::High => 1,
        },
    }
}
