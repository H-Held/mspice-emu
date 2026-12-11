// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! `power` messages (emu#028): codec and receiver rules against the
//! conformance vectors of MSpice `docs/protocol/conformance/power.jsonl`
//! (copied verbatim, MSpice `dev` a6ac6aa), endpoint rules with the
//! scripted target and with a fake adapter that reports a change after the
//! horizon.

// clippy.toml covers only test functions, not their helpers.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod client;

use std::io::Cursor;

use client::Client;
use mspice_emu_bridge::protocol::item::{Item, from_json};
use mspice_emu_bridge::protocol::{
    Encoding, Endpoint, Failure, Hello, Message, Mode, PinInfo, PinMapping, Pinmap, Power, Role,
    StopReason, TargetInfo, decode, encode,
};
use mspice_emu_bridge::{Adapter, Error, Level, PowerEvent, SimTime, Stop};

const VECTORS: &str = include_str!("conformance/power.jsonl");

fn field<'a>(item: &'a Item, key: &str) -> &'a Item {
    let Item::Map(map) = item else {
        panic!("not a map: {item:?}")
    };
    map.iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value)
        .unwrap_or_else(|| panic!("no field '{key}'"))
}

fn text(item: &Item) -> &str {
    match item {
        Item::Text(text) => text,
        other => panic!("not a text: {other:?}"),
    }
}

fn texts(item: &Item) -> Vec<String> {
    match item {
        Item::List(list) => list.iter().map(|item| text(item).to_string()).collect(),
        other => panic!("not a list: {other:?}"),
    }
}

fn uint(item: &Item) -> u64 {
    match item {
        Item::Int(value) => u64::try_from(*value).unwrap(),
        other => panic!("not an integer: {other:?}"),
    }
}

fn json(item: &Item) -> String {
    mspice_emu_bridge::protocol::item::to_json(item)
}

fn target() -> TargetInfo {
    TargetInfo {
        id: "fake".to_string(),
        name: "Fake".to_string(),
        resolution_ps: 1,
        pins: vec![PinInfo {
            name: "LED".to_string(),
            modes: vec![Mode::Out],
        }],
    }
}

fn endpoint_hello(capabilities: &[String]) -> Message {
    Message::Hello(Hello {
        role: Role::Endpoint,
        protocol: (0, 0),
        software: ("fake".to_string(), "0".to_string()),
        capabilities: capabilities.to_vec(),
        timeout_ms: None,
        selected: Some(0),
        targets: Some(vec![target()]),
    })
}

/// Engine-side receiver check of one endpoint message: the test client
/// reads a prepared stream (handshake with `agreed`, `t_acc`, the message,
/// `stopped`) and runs `advance` to `until`.
fn receive(agreed: &[String], t_acc: u64, until: u64, message: &[u8]) -> Result<(), String> {
    let mut stream = encode(&endpoint_hello(agreed), Encoding::Json);
    if t_acc > 0 {
        stream.extend(encode(
            &Message::Stopped {
                at: t_acc,
                reason: StopReason::Horizon,
            },
            Encoding::Json,
        ));
    }
    stream.extend(message);
    stream.push(b'\n');
    let at = from_json(message).map_or(until, |item| uint(field(&item, "t")));
    stream.extend(encode(
        &Message::Stopped {
            at,
            reason: StopReason::Event,
        },
        Encoding::Json,
    ));
    let mut client = Client::new(
        Box::new(Cursor::new(stream)),
        Box::new(std::io::sink()),
        Encoding::Json,
    );
    client.no_drain();
    let offered: Vec<&str> = agreed.iter().map(String::as_str).collect();
    client.hello_with(&offered);
    if t_acc > 0 {
        client.advance(t_acc).unwrap();
    }
    client.advance(until).map(|_| ())
}

#[test]
fn conformance_vectors_of_the_draft() {
    let mut checked = 0;
    for line in VECTORS.lines().filter(|line| !line.trim().is_empty()) {
        let case = from_json(line.as_bytes()).unwrap();
        let name = text(field(&case, "case"));
        match text(field(&case, "kind")) {
            "handshake" => {
                let mut endpoint = Endpoint::new(
                    target(),
                    Box::new(Fake::new(&[])),
                    texts(field(&case, "endpoint")),
                )
                .unwrap();
                let engine = texts(field(&case, "engine"));
                let engine: Vec<&str> = engine.iter().map(String::as_str).collect();
                endpoint
                    .handle(Client::engine_hello((0, 0), &engine))
                    .unwrap();
                assert_eq!(
                    endpoint.agreed_capabilities(),
                    texts(field(&case, "agreed")),
                    "{name}"
                );
            }
            "message" => {
                let raw = json(field(&case, "message"));
                let agreed = texts(field(&case, "agreed"));
                let t_acc = uint(field(&case, "t_acc"));
                let until = uint(field(&case, "until"));
                let decoded = decode(raw.as_bytes(), Encoding::Json, Role::Endpoint);
                let expect = field(&case, "expect");
                if let Item::Text(accept) = expect {
                    assert_eq!(accept, "accept", "{name}");
                    decoded.unwrap_or_else(|error| panic!("{name}: {error}"));
                    receive(&agreed, t_acc, until, raw.as_bytes())
                        .unwrap_or_else(|rule| panic!("{name}: {rule}"));
                    checked += 1;
                    continue;
                }
                let code = text(field(expect, "code"));
                let wanted = text(field(expect, "text"));
                match code {
                    "P0004" | "P0010" => {
                        let error = decoded.expect_err(name);
                        assert_eq!(error.code.to_string(), code, "{name}");
                        assert_eq!(error.text, wanted, "{name}");
                    }
                    "P0008" => {
                        // The endpoint never accepts `power` (only it sends
                        // `power`); before `pinmap` the state check comes
                        // first, as in the draft order.
                        let mut endpoint =
                            Endpoint::new(target(), Box::new(Fake::new(&[])), agreed.clone())
                                .unwrap();
                        let engine: Vec<&str> = agreed.iter().map(String::as_str).collect();
                        endpoint
                            .handle(Client::engine_hello((0, 0), &engine))
                            .unwrap();
                        let message =
                            Message::from_item(field(&case, "message"), Role::Engine).unwrap();
                        match endpoint.handle(message) {
                            Err(Failure::Protocol(error)) => {
                                assert_eq!(error.code.to_string(), code, "{name}");
                                assert_eq!(error.text, wanted, "{name}");
                            }
                            other => panic!("{name}: {other:?}"),
                        }
                    }
                    "P0003" | "P0007" | "P0009" => {
                        let rule = receive(&agreed, t_acc, until, raw.as_bytes()).expect_err(name);
                        assert!(
                            rule.starts_with(&format!("rule {code}: ")),
                            "{name}: {rule}"
                        );
                    }
                    other => panic!("{name}: no check for {other}"),
                }
            }
            other => panic!("{name}: unknown kind {other}"),
        }
        checked += 1;
    }
    assert_eq!(checked, 23);
}

#[test]
fn power_from_the_engine_is_p0008_in_every_state() {
    let mut endpoint = Endpoint::for_target("scripted").unwrap();
    endpoint
        .handle(Client::engine_hello((0, 0), &["power"]))
        .unwrap();
    endpoint.handle(pinmap("scripted", &["LED"])).unwrap();
    let error = match endpoint.handle(power(0, "cpu", "active", None)) {
        Err(Failure::Protocol(error)) => error,
        other => panic!("{other:?}"),
    };
    assert_eq!(error.code.to_string(), "P0008");
    assert_eq!(error.text, "unexpected message 'power' in state 'idle'");
}

fn power(t: u64, domain: &str, state: &str, clock_hz: Option<u64>) -> Message {
    Message::Power(Power {
        t,
        domain: domain.to_string(),
        state: state.to_string(),
        clock_hz,
        detail: None,
    })
}

fn stopped(at: u64, reason: StopReason) -> Message {
    Message::Stopped { at, reason }
}

fn edge(t: u64, pin: &str, level: u8) -> Message {
    Message::Edge {
        t,
        pin: pin.to_string(),
        level,
    }
}

/// Scripted target with engine capabilities `caps`, `LED` and `TX` mapped.
fn scripted(caps: &[&str]) -> Endpoint {
    let mut endpoint = Endpoint::for_target("scripted").unwrap();
    endpoint.handle(Client::engine_hello((0, 0), caps)).unwrap();
    endpoint.handle(pinmap("scripted", &["LED", "TX"])).unwrap();
    endpoint
}

fn pinmap(target: &str, pins: &[&str]) -> Message {
    Message::Pinmap(Pinmap {
        target: target.to_string(),
        pins: pins
            .iter()
            .map(|pin| PinMapping {
                pin: (*pin).to_string(),
                node: format!("n_{pin}"),
                mode: "out".to_string(),
                thresholds: None,
            })
            .collect(),
    })
}

fn advance(endpoint: &mut Endpoint, until: u64) -> Vec<Message> {
    endpoint.handle(Message::Advance { until }).unwrap().0
}

#[test]
fn scripted_target_reports_power_when_agreed() {
    // C1 for the test target: `power` offered; agreed: the changes of the
    // script, each one an early stop, after the pin events of their time.
    let mut endpoint = scripted(&["power"]);
    assert_eq!(endpoint.agreed_capabilities(), ["power"]);
    let mut all = Vec::new();
    for _ in 0..5 {
        all.extend(advance(&mut endpoint, 3_000_000));
    }
    assert_eq!(
        all,
        [
            edge(1_000_000, "LED", 1),
            stopped(1_000_000, StopReason::Event),
            edge(1_500_000, "TX", 1),
            stopped(1_500_000, StopReason::Event),
            edge(2_000_000, "LED", 0),
            edge(2_000_000, "TX", 0),
            power(2_000_000, "cpu", "idle", None),
            stopped(2_000_000, StopReason::Event),
            power(2_500_000, "cpu", "active", Some(16_000_000)),
            stopped(2_500_000, StopReason::Event),
            stopped(3_000_000, StopReason::Horizon),
        ]
    );
}

#[test]
fn engine_without_power_gets_no_power_message() {
    // C2: same script, `power` not agreed: no message, no early stop.
    let mut endpoint = scripted(&[]);
    assert!(endpoint.agreed_capabilities().is_empty());
    let mut all = Vec::new();
    for _ in 0..4 {
        all.extend(advance(&mut endpoint, 3_000_000));
    }
    assert_eq!(
        all,
        [
            edge(1_000_000, "LED", 1),
            stopped(1_000_000, StopReason::Event),
            edge(1_500_000, "TX", 1),
            stopped(1_500_000, StopReason::Event),
            edge(2_000_000, "LED", 0),
            edge(2_000_000, "TX", 0),
            stopped(2_000_000, StopReason::Event),
            stopped(3_000_000, StopReason::Horizon),
        ]
    );
}

/// Adapter that reports the given power changes in order, even when one
/// lies after the requested horizon (an emulator that notices the change
/// only after the horizon, emu#028 R4 edge case).
struct Fake {
    pins: Vec<String>,
    now: SimTime,
    changes: Vec<PowerEvent>,
    limits: Vec<u64>,
}

impl Fake {
    fn new(changes: &[(u64, &str)]) -> Self {
        Self {
            pins: vec!["LED".to_string()],
            now: SimTime::default(),
            changes: changes
                .iter()
                .map(|(t, state)| PowerEvent {
                    time: SimTime::from_ps(*t),
                    domain: "cpu".to_string(),
                    state: (*state).to_string(),
                    clock_hz: None,
                    detail: None,
                })
                .collect(),
            limits: Vec::new(),
        }
    }
}

impl Adapter for Fake {
    fn pins(&self) -> &[String] {
        &self.pins
    }

    fn now(&self) -> SimTime {
        self.now
    }

    fn level(&self, _: &str) -> Result<Level, Error> {
        Ok(Level::Low)
    }

    fn advance(&mut self, until: SimTime) -> Result<Stop, Error> {
        self.limits.push(until.as_ps());
        if !self.changes.is_empty() {
            let change = self.changes.remove(0);
            self.now = self.now.max(change.time.min(until));
            return Ok(Stop::Power(change));
        }
        self.now = until.max(self.now);
        Ok(Stop::Reached(until))
    }

    fn capabilities(&self) -> Vec<String> {
        vec!["power".to_string()]
    }
}

fn fake(changes: &[(u64, &str)], caps: &[&str]) -> Endpoint {
    let adapter = Fake::new(changes);
    let capabilities = adapter.capabilities();
    let mut endpoint = Endpoint::new(target(), Box::new(adapter), capabilities).unwrap();
    endpoint.handle(Client::engine_hello((0, 0), caps)).unwrap();
    endpoint.handle(pinmap("fake", &["LED"])).unwrap();
    endpoint
}

#[test]
fn change_after_the_horizon_is_held_with_its_time() {
    // C6: reported during the horizon [0, 1000] for 1500 ps: not sent
    // there (would be P0007), sent in the next horizon with t = 1500.
    let mut endpoint = fake(&[(1500, "light_sleep")], &["power"]);
    assert_eq!(
        advance(&mut endpoint, 1000),
        [stopped(1000, StopReason::Horizon)]
    );
    assert_eq!(
        advance(&mut endpoint, 1200),
        [stopped(1200, StopReason::Horizon)]
    );
    assert_eq!(
        advance(&mut endpoint, 4000),
        [
            power(1500, "cpu", "light_sleep", None),
            stopped(1500, StopReason::Event)
        ]
    );
    assert_eq!(endpoint.accepted_time(), 1500);
    assert_eq!(
        advance(&mut endpoint, 4000),
        [stopped(4000, StopReason::Horizon)]
    );
}

#[test]
fn held_change_at_the_time_of_a_later_one_keeps_the_order() {
    // Held 1500 first, then a change at 1500 inside the next horizon: both
    // at 1500, the held one first (non-decreasing times, later one wins).
    let mut endpoint = fake(&[(1500, "light_sleep"), (1500, "active")], &["power"]);
    assert_eq!(
        advance(&mut endpoint, 1000),
        [stopped(1000, StopReason::Horizon)]
    );
    assert_eq!(
        advance(&mut endpoint, 2000),
        [
            power(1500, "cpu", "light_sleep", None),
            power(1500, "cpu", "active", None),
            stopped(1500, StopReason::Event)
        ]
    );
}

#[test]
fn held_change_without_agreed_power_is_dropped() {
    let mut endpoint = fake(&[(1500, "light_sleep")], &[]);
    assert_eq!(
        advance(&mut endpoint, 1000),
        [stopped(1000, StopReason::Horizon)]
    );
    assert_eq!(
        advance(&mut endpoint, 4000),
        [stopped(4000, StopReason::Horizon)]
    );
}
