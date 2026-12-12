// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! Endpoint side of the session rules (DRAFT.md sections 5 to 8), without
//! I/O. A rejected message changes nothing.

use super::error::ProtocolError;
use super::message::{
    ByeReason, Hello, Message, Mode, PinInfo, Polarity, Power, Pwm, Role, StopReason, TargetInfo,
    Uart,
};
use crate::version::{EMU_VERSION, PROTOCOL_MAX, PROTOCOL_MIN};
use crate::{
    Adapter, Error, Level, PowerEvent, PwmEvent, SampleRequest, SimTime, StartOptions, Stop,
    UartEvent,
};

/// Default reply timeout `T_REPLY` in ms when the engine `hello` sets none.
const DEFAULT_TIMEOUT_MS: u64 = 10_000;

/// Endpoint states (DRAFT.md section 8, endpoint view).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Connected,
    Ready,
    Idle,
    Running,
    Closed,
}

impl State {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Connected => "connected",
            Self::Ready => "ready",
            Self::Idle => "idle",
            Self::Running => "running",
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

/// A PWM sent as `edge` messages: the engine did not agree to `pwm`
/// (emu#006 R6). Edges at `start + k * period` (active) and
/// `start + k * period + high` (inactive).
#[derive(Clone, Debug)]
struct PwmEdges {
    pin: String,
    period: u64,
    high: u64,
    active: Level,
    /// Start of the current period.
    start: u64,
    /// Time and level of the next edge.
    next: u64,
    level: Level,
}

impl PwmEdges {
    fn new(pwm: &PwmEvent) -> Self {
        let active = if pwm.active_high {
            Level::High
        } else {
            Level::Low
        };
        let level = if pwm.high_ps > 0 {
            active
        } else {
            opposite(active)
        };
        Self {
            pin: pwm.pin.clone(),
            period: pwm.period_ps,
            high: pwm.high_ps,
            active,
            start: pwm.time.as_ps(),
            next: pwm.time.as_ps(),
            level,
        }
    }

    /// The edge at `next`; then moves to the following one. `false`: the
    /// level stays from now on (duty 0 or 100 %).
    fn take(&mut self) -> (Message, bool) {
        let message = edge(self.next, self.pin.clone(), self.level);
        if self.high == 0 || self.high >= self.period {
            return (message, false);
        }
        if self.level == self.active {
            self.next = self.start + self.high;
            self.level = opposite(self.active);
        } else {
            self.start += self.period;
            self.next = self.start;
            self.level = self.active;
        }
        (message, true)
    }
}

fn opposite(level: Level) -> Level {
    match level {
        Level::Low => Level::High,
        Level::High => Level::Low,
    }
}

/// The `sample` that waits for its `value`.
#[derive(Clone, Debug)]
struct OpenSample {
    id: u64,
    t: u64,
    pin: String,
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
    /// `until` of the `advance` in state `running`.
    until: Option<u64>,
    sample: Option<OpenSample>,
    next_sample_id: u64,
    /// Output events at this time were sent before the open sample (emu#015):
    /// after its value, the run collects the rest of this time and stops here.
    event_time: Option<SimTime>,
    /// Unmapped pins already logged with `EMU014`.
    ignored: Vec<String>,
    /// Running PWMs sent as edges (no agreed `pwm`).
    pwm_edges: Vec<PwmEdges>,
    /// `power` changes after the horizon they were reported in (emu#028
    /// R4), sorted by time: sent in a later horizon with `t` unchanged.
    held_power: Vec<PowerEvent>,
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

/// Capabilities the endpoint does not implement yet. `Endpoint::new` rejects
/// them with `EMU029` (decision 2026-12-11-016, variant A): a clear rejection
/// instead of a half implementation.
pub const NOT_IMPLEMENTED: [&str; 1] = ["checkpoint"];

impl Endpoint {
    /// `capabilities`: what this endpoint offers in its `hello`.
    ///
    /// # Errors
    ///
    /// `EMU029` if `capabilities` names one of [`NOT_IMPLEMENTED`].
    pub fn new(
        target: TargetInfo,
        adapter: Box<dyn Adapter>,
        capabilities: Vec<String>,
    ) -> Result<Self, Error> {
        if let Some(capability) = capabilities
            .iter()
            .find(|cap| NOT_IMPLEMENTED.contains(&cap.as_str()))
        {
            return Err(Error::CapabilityNotImplemented {
                capability: capability.clone(),
            });
        }
        Ok(Self {
            target,
            adapter,
            offered: capabilities,
            state: State::Connected,
            agreed: Vec::new(),
            timeout_ms: DEFAULT_TIMEOUT_MS,
            t_acc: 0,
            mapped: Vec::new(),
            pending: Vec::new(),
            until: None,
            sample: None,
            next_sample_id: 0,
            event_time: None,
            ignored: Vec::new(),
            pwm_edges: Vec::new(),
            held_power: Vec::new(),
        })
    }

    /// Endpoint for a target of the target list, without start options.
    pub fn for_target(id: &str) -> Result<Self, Error> {
        Self::for_target_with(id, &StartOptions::default())
    }

    /// Endpoint for a target of the target list. Pin modes, resolution and
    /// capabilities come from the adapter.
    pub fn for_target_with(id: &str, options: &StartOptions) -> Result<Self, Error> {
        let target = crate::find_target(id)?;
        let adapter = crate::start_with(id, options)?;
        let info = TargetInfo {
            id: target.id.to_string(),
            name: target.name.to_string(),
            resolution_ps: adapter.resolution_ps(),
            pins: adapter
                .pins()
                .iter()
                .map(|name| {
                    let caps = adapter.caps(name);
                    let modes = [
                        (caps.output, Mode::Out),
                        (caps.input, Mode::In),
                        (caps.adc, Mode::Adc),
                    ]
                    .into_iter()
                    .filter_map(|(offered, mode)| offered.then_some(mode))
                    .collect();
                    PinInfo {
                        name: name.clone(),
                        modes,
                    }
                })
                .collect(),
        };
        let capabilities = adapter.capabilities();
        Self::new(info, adapter, capabilities)
    }

    pub const fn state(&self) -> State {
        self.state
    }

    /// `true` while a `sample` waits for its `value` (a reply is due).
    pub const fn sample_open(&self) -> bool {
        self.sample.is_some()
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
    /// Ends a running `advance` from another thread (client gone), if the
    /// adapter can.
    pub fn stopper(&self) -> Option<crate::Stopper> {
        self.adapter.stopper()
    }

    /// Runtime memory report of the adapter (emu#022 R4).
    pub fn run_report(&self) -> Option<crate::mem::RunReport> {
        self.adapter.run_report()
    }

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
            State::Running => matches!(message, Message::Value { .. } | Message::Bye(_)),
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
                let adapter = &self.adapter;
                let target = pinmap.check_with(std::slice::from_ref(&self.target), &|pin| {
                    adapter.output_refused(pin)
                })?;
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
                let adc: Vec<String> = self
                    .mapped
                    .iter()
                    .filter(|(_, mode)| *mode == Mode::Adc)
                    .map(|(pin, _)| pin.clone())
                    .collect();
                self.adapter.map_adc(&adc)?;
                self.state = State::Idle;
                Ok((Vec::new(), Outcome::Continue))
            }
            Message::Edge { t, ref pin, level } => {
                self.input(name, t, pin)?;
                let level = if level == 0 { Level::Low } else { Level::High };
                self.adapter.input_edge(SimTime::from_ps(t), pin, level)?;
                Ok((Vec::new(), Outcome::Continue))
            }
            Message::Uart(uart) => {
                if self.mode_of(&uart.pin) == Some(Mode::In)
                    && !self.adapter.uart_receiver(&uart.pin)
                {
                    return Err(ProtocolError::invalid(
                        "pin",
                        name,
                        format!("pin '{}' has no UART receiver", uart.pin),
                    )
                    .into());
                }
                self.input(name, uart.t, &uart.pin)?;
                self.adapter.input_uart(&UartEvent {
                    time: SimTime::from_ps(uart.t),
                    pin: uart.pin,
                    baud: uart.baud,
                    format: uart.format,
                    data: uart.data,
                })?;
                Ok((Vec::new(), Outcome::Continue))
            }
            Message::Advance { until } => self.advance(until),
            Message::Value { id, t, pin, volts } => self.value(id, t, &pin, volts),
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
            // Checkpoint, restore: `Endpoint::new` never offers the capability,
            // so P0009 above.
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
        if self.agreed.iter().any(|cap| cap == "power") {
            self.adapter.enable_power()?;
        }
        self.timeout_ms = engine.timeout_ms.unwrap_or(DEFAULT_TIMEOUT_MS);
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
        self.until = Some(until);
        self.state = State::Running;
        self.run()
    }

    /// Answer to the open `sample`; the run goes on.
    fn value(
        &mut self,
        id: u64,
        t: u64,
        pin: &str,
        volts: f64,
    ) -> Result<(Vec<Message>, Outcome), Failure> {
        let Some(open) = &self.sample else {
            return Err(ProtocolError::invalid("id", "value", "no sample open").into());
        };
        let mismatch = if id != open.id {
            Some(("id", open.id.to_string()))
        } else if t != open.t {
            Some(("t", open.t.to_string()))
        } else if pin != open.pin {
            Some(("pin", open.pin.clone()))
        } else {
            None
        };
        if let Some((field, expected)) = mismatch {
            return Err(
                ProtocolError::invalid(field, "value", format!("must equal {expected}")).into(),
            );
        }
        self.adapter.value(volts)?;
        self.sample = None;
        self.run()
    }

    /// Runs the adapter until `stopped` or the next `sample`.
    fn run(&mut self) -> Result<(Vec<Message>, Outcome), Failure> {
        let Some(until) = self.until else {
            return Err(ProtocolError::unexpected("value", self.state.as_str()).into());
        };
        let mut events = Vec::new();
        let resumed = self.event_time.take();
        let at = if let Some(t_e) = resumed {
            if let Some(sample) = self.rest_at(t_e, &mut events)? {
                events.push(sample);
                return Ok((events, Outcome::Continue));
            }
            events.extend(self.pwm_edges_at(t_e.as_ps()));
            t_e.as_ps()
        } else {
            loop {
                // The adapter must not run past the next PWM edge or held
                // power change it does not see.
                let synthetic = self
                    .pwm_edges
                    .iter()
                    .map(|pwm| pwm.next)
                    .chain(self.held_power.first().map(|power| power.time.as_ps()))
                    .min();
                let limit = synthetic.map_or(until, |t| t.min(until));
                let first = match self.adapter.advance(SimTime::from_ps(limit))? {
                    Stop::Reached(_) if synthetic == Some(limit) => {
                        events.extend(self.held_power_at(limit));
                        events.extend(self.pwm_edges_at(limit));
                        break limit;
                    }
                    Stop::Reached(_) => break until,
                    Stop::Sample(request) => {
                        return Ok((vec![self.open_sample(request)], Outcome::Continue));
                    }
                    stop => stop,
                };
                let Some((t_e, message)) = self.output(first) else {
                    // Pin not mapped as `out`: not reported, no early stop.
                    continue;
                };
                // Held changes at `t_e` were reported first (emu#028).
                events.extend(self.held_power_at(t_e.as_ps()));
                events.push(message);
                if let Some(sample) = self.rest_at(t_e, &mut events)? {
                    // Events first, then the sample of the same time (R2).
                    events.push(sample);
                    return Ok((events, Outcome::Continue));
                }
                events.extend(self.pwm_edges_at(t_e.as_ps()));
                break t_e.as_ps();
            }
        };
        let reason = if events.is_empty() && resumed.is_none() {
            StopReason::Horizon
        } else {
            // Speculative inputs after `t_e` are dropped (DRAFT.md section 7).
            self.adapter.discard_inputs_after(SimTime::from_ps(at))?;
            StopReason::Event
        };
        self.pending.clear();
        self.until = None;
        self.state = State::Idle;
        self.t_acc = at;
        events.push(Message::Stopped { at, reason });
        Ok((events, Outcome::Continue))
    }

    /// Opens a sample for the engine; the run waits for its `value`.
    fn open_sample(&mut self, request: SampleRequest) -> Message {
        let id = self.next_sample_id;
        self.next_sample_id = (id + 1) % (1 << 32);
        let t = request.time.as_ps();
        self.sample = Some(OpenSample {
            id,
            t,
            pin: request.pin.clone(),
        });
        Message::Sample {
            id,
            t,
            pin: request.pin,
        }
    }

    /// Every further output event at `t_e` into `events`. A `Sample` there
    /// is opened and returned; the run goes on at `t_e` after its value.
    fn rest_at(
        &mut self,
        t_e: SimTime,
        events: &mut Vec<Message>,
    ) -> Result<Option<Message>, Failure> {
        loop {
            match self.adapter.advance(t_e)? {
                Stop::Sample(request) => {
                    self.event_time = Some(t_e);
                    return Ok(Some(self.open_sample(request)));
                }
                next @ (Stop::Event(_) | Stop::Uart(_) | Stop::Pwm(_) | Stop::Power(_)) => {
                    if let Some((_, message)) = self.output(next) {
                        events.push(message);
                    }
                }
                _ => return Ok(None),
            }
        }
    }

    /// `power` messages of the held changes at `t`.
    fn held_power_at(&mut self, t: u64) -> Vec<Message> {
        let count = self
            .held_power
            .iter()
            .take_while(|power| power.time.as_ps() == t)
            .count();
        self.held_power.drain(..count).map(power).collect()
    }

    /// A `power` change from the adapter: `None` when the engine did not
    /// agree `power` (dropped, no early stop) or when it lies after the
    /// granted horizon (held for a later horizon, `t` unchanged).
    fn power_output(&mut self, event: PowerEvent) -> Option<(SimTime, Message)> {
        if !self.agreed.iter().any(|cap| cap == "power") {
            return None;
        }
        if self.until.is_some_and(|until| event.time.as_ps() > until) {
            let at = self
                .held_power
                .iter()
                .position(|held| held.time > event.time)
                .unwrap_or(self.held_power.len());
            self.held_power.insert(at, event);
            return None;
        }
        Some((event.time, power(event)))
    }

    /// `edge` messages of the PWMs sent as edges that are due at `t`.
    fn pwm_edges_at(&mut self, t: u64) -> Vec<Message> {
        let mut messages = Vec::new();
        self.pwm_edges.retain_mut(|pwm| {
            if pwm.next != t {
                return true;
            }
            let (message, more) = pwm.take();
            messages.push(message);
            more
        });
        messages
    }

    /// Output event as a message, if its pin is mapped as `out`. A pin
    /// without mapping is logged once (`EMU014`).
    fn output(&mut self, stop: Stop) -> Option<(SimTime, Message)> {
        let stop = match stop {
            Stop::Power(event) => return self.power_output(event),
            other => other,
        };
        let pin = match &stop {
            Stop::Event(event) => event.pin.as_str(),
            Stop::Uart(uart) => uart.pin.as_str(),
            Stop::Pwm(pwm) => pwm.pin.as_str(),
            _ => "",
        };
        // An edge or a new PWM ends a PWM on the same pin (DRAFT.md 9.5).
        if matches!(stop, Stop::Event(_) | Stop::Pwm(_)) {
            self.pwm_edges.retain(|pwm| pwm.pin != pin);
        }
        if self.mode_of(pin).is_none() && !self.ignored.iter().any(|name| name == pin) {
            eprintln!("warning EMU014: pin {pin} is not mapped, change ignored");
            self.ignored.push(pin.to_string());
        }
        match stop {
            Stop::Event(event) if self.mode_of(&event.pin) == Some(Mode::Out) => {
                Some((event.time, edge(event.time.as_ps(), event.pin, event.level)))
            }
            Stop::Pwm(pwm) if self.mode_of(&pwm.pin) == Some(Mode::Out) => {
                if self.agreed.iter().any(|cap| cap == "pwm") {
                    let message = Message::Pwm(Pwm {
                        t: pwm.time.as_ps(),
                        channel: pwm.channel,
                        pin: pwm.pin,
                        pin_n: None,
                        period_ps: pwm.period_ps,
                        high_ps: pwm.high_ps,
                        dead_ps: None,
                        polarity: if pwm.active_high {
                            Polarity::High
                        } else {
                            Polarity::Low
                        },
                    });
                    Some((pwm.time, message))
                } else {
                    let mut edges = PwmEdges::new(&pwm);
                    let (message, more) = edges.take();
                    if more {
                        self.pwm_edges.push(edges);
                    }
                    Some((pwm.time, message))
                }
            }
            Stop::Uart(uart) if self.mode_of(&uart.pin) == Some(Mode::Out) => Some((
                uart.time,
                Message::Uart(Uart {
                    t: uart.time.as_ps(),
                    pin: uart.pin,
                    baud: uart.baud,
                    format: uart.format,
                    data: uart.data,
                }),
            )),
            _ => None,
        }
    }
}

fn power(event: PowerEvent) -> Message {
    Message::Power(Power {
        t: event.time.as_ps(),
        domain: event.domain,
        state: event.state,
        clock_hz: event.clock_hz,
        detail: event.detail,
    })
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
