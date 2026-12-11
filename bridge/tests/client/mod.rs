// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! Engine-side test client. Shares only the framing and message codec with
//! the endpoint (R7). Every rule check here (states, time order, horizon,
//! early stop) is written again from DRAFT.md section 7, not taken from the
//! endpoint.

#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::{Read, Write};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use mspice_emu_bridge::protocol::{
    ByeReason, Encoding, FrameBuffer, Hello, Message, PinMapping, Pinmap, Role, StopReason, decode,
    encode,
};

/// Default wait for one reply. Every step of the eval has 10 s.
pub const STEP: Duration = Duration::from_secs(10);

/// What a receive gave.
#[derive(Debug, PartialEq)]
pub enum Got {
    Message(Message),
    /// Undecodable frame: the client's own `P0004` text.
    Bad(String),
    Closed,
    Timeout,
}

pub struct Client {
    encoding: Encoding,
    frames: FrameBuffer,
    requests: Sender<()>,
    chunks: Receiver<Option<Vec<u8>>>,
    outstanding: bool,
    closed: bool,
    /// Check for messages after `stopped` (100 ms read). Off on Windows
    /// pipes: a pending synchronous read there blocks the next write and
    /// cannot be cancelled without `unsafe`.
    drain: bool,
    writer: Box<dyn Write + Send>,
    // Rule state of the engine side.
    t_acc: u64,
    out_pins: Vec<String>,
    adc_pins: Vec<String>,
    /// Capabilities agreed in the last handshake.
    agreed: Vec<String>,
}

impl Client {
    /// Reads happen only on request, never while the client writes: a
    /// blocking read and a write on one Windows pipe handle would block each
    /// other.
    pub fn new(
        reader: Box<dyn Read + Send>,
        writer: Box<dyn Write + Send>,
        encoding: Encoding,
    ) -> Self {
        let (requests, wanted) = mpsc::channel::<()>();
        let (sender, chunks) = mpsc::channel();
        let mut reader = reader;
        thread::spawn(move || {
            let mut buffer = vec![0u8; 65_536];
            while wanted.recv().is_ok() {
                let chunk = match reader.read(&mut buffer) {
                    Ok(0) | Err(_) => None,
                    Ok(count) => Some(buffer[..count].to_vec()),
                };
                let end = chunk.is_none();
                if sender.send(chunk).is_err() || end {
                    return;
                }
            }
        });
        Self {
            encoding,
            frames: FrameBuffer::new(encoding),
            requests,
            chunks,
            outstanding: false,
            closed: false,
            drain: true,
            writer,
            t_acc: 0,
            out_pins: Vec::new(),
            adc_pins: Vec::new(),
            agreed: Vec::new(),
        }
    }

    pub fn tcp(addr: &str, encoding: Encoding) -> Self {
        let stream = std::net::TcpStream::connect(addr).unwrap();
        stream.set_nodelay(true).unwrap();
        let reader = stream.try_clone().unwrap();
        Self::new(Box::new(reader), Box::new(stream), encoding)
    }

    /// `spec` as printed by the endpoint: `tcp:...`, `unix:...`, `pipe:...`.
    pub fn connect(spec: &str, encoding: Encoding) -> Self {
        if let Some(addr) = spec.strip_prefix("tcp:") {
            return Self::tcp(addr, encoding);
        }
        #[cfg(unix)]
        if let Some(path) = spec.strip_prefix("unix:") {
            let stream = std::os::unix::net::UnixStream::connect(path).unwrap();
            let reader = stream.try_clone().unwrap();
            return Self::new(Box::new(reader), Box::new(stream), encoding);
        }
        #[cfg(windows)]
        if let Some(name) = spec.strip_prefix("pipe:") {
            let file = std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(format!(r"\\.\pipe\{name}"))
                .unwrap();
            let reader = file.try_clone().unwrap();
            let mut client = Self::new(Box::new(reader), Box::new(file), encoding);
            client.drain = false;
            return client;
        }
        panic!("unsupported address {spec}");
    }

    /// No 100 ms check for messages after `stopped` (a scripted reader
    /// that holds the following frames already).
    pub const fn no_drain(&mut self) {
        self.drain = false;
    }

    pub const fn accepted_time(&self) -> u64 {
        self.t_acc
    }

    pub fn send(&mut self, message: &Message) {
        self.send_raw(&encode(message, self.encoding));
    }

    /// Writes raw bytes. A failed write (peer closed) is ignored: the next
    /// receive reports the close.
    pub fn send_raw(&mut self, bytes: &[u8]) {
        let _ = self.writer.write_all(bytes);
        let _ = self.writer.flush();
    }

    /// Next message from the endpoint, at most `timeout`.
    pub fn recv(&mut self, timeout: Duration) -> Got {
        let end = Instant::now() + timeout;
        loop {
            match self.frames.next_frame() {
                Err(error) => return Got::Bad(error.text),
                Ok(Some(payload)) => {
                    return match decode(&payload, self.encoding, Role::Endpoint) {
                        Ok(message) => Got::Message(message),
                        Err(error) => Got::Bad(self.not_agreed(&payload).unwrap_or(error.text)),
                    };
                }
                Ok(None) => {}
            }
            if self.closed {
                return Got::Closed;
            }
            if !self.outstanding {
                if self.requests.send(()).is_err() {
                    self.closed = true;
                    continue;
                }
                self.outstanding = true;
            }
            match self
                .chunks
                .recv_timeout(end.saturating_duration_since(Instant::now()))
            {
                Ok(Some(bytes)) => {
                    self.outstanding = false;
                    self.frames.push(&bytes);
                }
                Ok(None) | Err(RecvTimeoutError::Disconnected) => {
                    self.outstanding = false;
                    self.closed = true;
                }
                Err(RecvTimeoutError::Timeout) => return Got::Timeout,
            }
        }
    }

    /// Draft order of checks (DRAFT.md 9.14): capability before fields. For
    /// an undecodable frame whose type needs a capability that was not
    /// agreed: the rule text.
    fn not_agreed(&self, payload: &[u8]) -> Option<String> {
        use mspice_emu_bridge::protocol::item::{Item, from_cbor, from_json};
        let item = match self.encoding {
            Encoding::Json => from_json(payload).ok()?,
            Encoding::Cbor => from_cbor(payload).ok()?,
        };
        let Item::Map(map) = item else { return None };
        let kind = map.iter().find_map(|(key, value)| match value {
            Item::Text(text) if key == "type" => Some(text.clone()),
            _ => None,
        })?;
        let capability = match kind.as_str() {
            "pwm" | "pulses" | "sample" | "uart" | "power" => kind.as_str(),
            "checkpoint" | "restore" => "checkpoint",
            _ => return None,
        };
        (!self.agreed.iter().any(|cap| cap == capability)).then(|| {
            format!("rule P0009: '{kind}' needs capability '{capability}', which was not agreed")
        })
    }

    /// Expects `bye` `error` and then the close. Returns `(code, text)`.
    pub fn expect_error(&mut self, timeout: Duration) -> (String, String) {
        match self.recv(timeout) {
            Got::Message(Message::Bye(ByeReason::Error { code, text })) => {
                // Sender closes after T_BYE at the latest; this side closes
                // now.
                (code, text)
            }
            other => panic!("expected bye with error, got {other:?}"),
        }
    }

    /// `true` if the endpoint closes within `timeout` without sending more.
    pub fn closes_within(&mut self, timeout: Duration) -> bool {
        matches!(self.recv(timeout), Got::Closed)
    }

    pub fn engine_hello(protocol: (u64, u64), capabilities: &[&str]) -> Message {
        Message::Hello(Hello {
            role: Role::Engine,
            protocol,
            software: ("mspice-test".to_string(), "0.0.0".to_string()),
            capabilities: capabilities.iter().map(|cap| (*cap).to_string()).collect(),
            timeout_ms: Some(10_000),
            selected: None,
            targets: None,
        })
    }

    /// Handshake with protocol 0..0. Checks the endpoint `hello` (rules of
    /// section 5) and returns it.
    pub fn hello(&mut self) -> Hello {
        self.send(&Self::engine_hello((0, 0), &[]));
        match self.recv(STEP) {
            Got::Message(Message::Hello(hello)) => {
                assert_eq!(hello.role, Role::Endpoint, "rule: endpoint hello role");
                let selected = hello.selected.expect("rule: endpoint hello has 'selected'");
                assert!(
                    hello.protocol.0 <= selected && selected <= hello.protocol.1 && selected == 0,
                    "rule: selected {selected} must be the highest common version 0"
                );
                self.agreed = Vec::new();
                assert!(
                    hello
                        .targets
                        .as_ref()
                        .is_some_and(|targets| !targets.is_empty()),
                    "rule: endpoint hello lists targets"
                );
                hello
            }
            other => panic!("expected endpoint hello, got {other:?}"),
        }
    }

    /// Handshake like [`Client::hello`] with engine `capabilities`.
    pub fn hello_with(&mut self, capabilities: &[&str]) -> Hello {
        self.send(&Self::engine_hello((0, 0), capabilities));
        match self.recv(STEP) {
            Got::Message(Message::Hello(hello)) => {
                assert_eq!(hello.role, Role::Endpoint, "rule: endpoint hello role");
                self.agreed = hello
                    .capabilities
                    .iter()
                    .filter(|cap| capabilities.contains(&cap.as_str()))
                    .cloned()
                    .collect();
                hello
            }
            other => panic!("expected endpoint hello, got {other:?}"),
        }
    }

    /// Maps `(pin, mode)` pairs on `target`. No reply is expected.
    pub fn pinmap_modes(&mut self, target: &str, pins: &[(&str, &str)]) {
        self.send(&Message::Pinmap(Pinmap {
            target: target.to_string(),
            pins: pins
                .iter()
                .map(|(pin, mode)| PinMapping {
                    pin: (*pin).to_string(),
                    node: format!("node_{pin}"),
                    mode: (*mode).to_string(),
                    // ATmega328P at 5 V: 0.3 and 0.6 VCC.
                    thresholds: (*mode == "in").then_some((1.5, 3.0)),
                })
                .collect(),
        }));
        let with = |wanted: &str| {
            pins.iter()
                .filter(|(_, mode)| *mode == wanted)
                .map(|(pin, _)| (*pin).to_string())
                .collect()
        };
        self.out_pins = with("out");
        self.adc_pins = with("adc");
        self.t_acc = 0;
    }

    /// Maps `pins` as `out` on `target`. No reply is expected on success.
    pub fn pinmap(&mut self, target: &str, pins: &[&str]) {
        self.send(&Message::Pinmap(Pinmap {
            target: target.to_string(),
            pins: pins
                .iter()
                .map(|pin| PinMapping {
                    pin: (*pin).to_string(),
                    node: format!("node_{pin}"),
                    mode: "out".to_string(),
                    thresholds: None,
                })
                .collect(),
        }));
        self.out_pins = pins.iter().map(|pin| (*pin).to_string()).collect();
        self.t_acc = 0;
    }

    /// Sends `advance` and collects events up to `stopped`, checking the
    /// time rules of section 7. Then waits 100 ms: any further message is a
    /// rule violation (nothing may follow `stopped` in state `idle`).
    pub fn advance(&mut self, until: u64) -> Result<Vec<Message>, String> {
        self.advance_answering(until, &|pin| {
            panic!("test bug: no voltage for sample on {pin}")
        })
    }

    /// Like [`Client::advance`]; answers every `sample` at once with
    /// `volts(pin)` (section 7: the engine has computed the horizon). The
    /// returned list holds the `sample` messages too.
    pub fn advance_answering(
        &mut self,
        until: u64,
        volts: &dyn Fn(&str) -> f64,
    ) -> Result<Vec<Message>, String> {
        assert!(until > self.t_acc, "test bug: until must exceed t_acc");
        self.send(&Message::Advance { until });
        let mut events: Vec<Message> = Vec::new();
        let mut first: Option<u64> = None;
        let mut last = self.t_acc;
        loop {
            let message = match self.recv(STEP) {
                Got::Message(message) => message,
                Got::Bad(rule) if rule.starts_with("rule ") => return Err(rule),
                other => return Err(format!("rule: no 'stopped' after 'advance', got {other:?}")),
            };
            match &message {
                Message::Sample { id, t, pin } => {
                    if !self.adc_pins.contains(pin) {
                        return Err(format!("rule: 'sample' on pin '{pin}' not mapped as 'adc'"));
                    }
                    if *t < self.t_acc || *t > until {
                        return Err(format!(
                            "rule: 'sample' at {t} ps outside [{}, {until}]",
                            self.t_acc
                        ));
                    }
                    if first.is_some() {
                        return Err("rule: 'sample' after an output event".to_string());
                    }
                    let reply = Message::Value {
                        id: *id,
                        t: *t,
                        pin: pin.clone(),
                        volts: volts(pin),
                    };
                    events.push(message.clone());
                    self.send(&reply);
                }
                Message::Edge { t, pin, .. }
                | Message::Uart(mspice_emu_bridge::protocol::Uart { t, pin, .. })
                | Message::Pwm(mspice_emu_bridge::protocol::Pwm { t, pin, .. }) => {
                    let kind = message.type_name();
                    if !self.out_pins.contains(pin) {
                        return Err(format!("rule: '{kind}' on pin '{pin}' not mapped as 'out'"));
                    }
                    if *t < self.t_acc {
                        return Err(format!(
                            "rule P0003: '{kind}' at {t} ps before t_acc {} ps",
                            self.t_acc
                        ));
                    }
                    if *t > until {
                        return Err(format!(
                            "rule P0007: '{kind}' at {t} ps after until {until} ps"
                        ));
                    }
                    if *t < last {
                        return Err(format!(
                            "rule: '{kind}' at {t} ps before previous event {last} ps"
                        ));
                    }
                    if let Some(t_e) = first
                        && *t > t_e
                    {
                        return Err(format!(
                            "rule: early stop: '{kind}' at {t} ps after first event time {t_e} ps"
                        ));
                    }
                    first.get_or_insert(*t);
                    last = *t;
                    events.push(message);
                }
                Message::Power(mspice_emu_bridge::protocol::Power { t, .. }) => {
                    // DRAFT.md 9.14: an output event without a pin.
                    if !self.agreed.iter().any(|cap| cap == "power") {
                        return Err(
                            "rule P0009: 'power' needs capability 'power', which was not agreed"
                                .to_string(),
                        );
                    }
                    if *t < self.t_acc {
                        return Err(format!(
                            "rule P0003: 'power' at {t} ps before t_acc {} ps",
                            self.t_acc
                        ));
                    }
                    if *t > until {
                        return Err(format!(
                            "rule P0007: 'power' at {t} ps after until {until} ps"
                        ));
                    }
                    if *t < last {
                        return Err(format!(
                            "rule: 'power' at {t} ps before previous event {last} ps"
                        ));
                    }
                    if let Some(t_e) = first
                        && *t > t_e
                    {
                        return Err(format!(
                            "rule: early stop: 'power' at {t} ps after first event time {t_e} ps"
                        ));
                    }
                    first.get_or_insert(*t);
                    last = *t;
                    events.push(message);
                }
                Message::Stopped { at, reason } => {
                    match (reason, first) {
                        (StopReason::Event, Some(t_e)) if *at == t_e => {}
                        (StopReason::Horizon, None) if *at == until => {}
                        _ => {
                            return Err(format!(
                                "rule: 'stopped' at {at} ps reason {reason:?} with first event {first:?}, until {until}"
                            ));
                        }
                    }
                    self.t_acc = *at;
                    events.push(message);
                    break;
                }
                other => {
                    return Err(format!(
                        "rule: unexpected message '{}' in state 'running'",
                        other.type_name()
                    ));
                }
            }
        }
        if !self.drain {
            return Ok(events);
        }
        match self.recv(Duration::from_millis(100)) {
            Got::Timeout => Ok(events),
            Got::Message(extra) => Err(format!(
                "rule: message '{}' after 'stopped' in state 'idle'",
                extra.type_name()
            )),
            other => Err(format!("rule: after 'stopped' got {other:?}")),
        }
    }

    pub fn bye(&mut self) {
        self.send(&Message::Bye(ByeReason::Done));
    }
}
