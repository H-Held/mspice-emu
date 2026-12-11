// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! PWM output of the endpoint (emu#006 R6): `pwm` message with agreed
//! capability `pwm`, otherwise `edge` messages at the PWM times, with a fake
//! adapter.

// clippy.toml covers only test functions, not their helpers.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod client;

use std::sync::{Arc, Mutex};

use client::Client;
use mspice_emu_bridge::protocol::{
    Endpoint, Message, Mode, PinInfo, PinMapping, Pinmap, Polarity, Pwm, StopReason, TargetInfo,
};
use mspice_emu_bridge::{Adapter, Error, Level, PinCaps, PinEvent, PwmEvent, SimTime, Stop};

/// PWM on `LED` at 100 ps (period 40 ps, high `high` ps), plain edge on
/// `LED` at 500 ps (ends the PWM). Records every `advance` limit.
struct FakePwm {
    pins: Vec<String>,
    now: SimTime,
    high: u64,
    step: u8,
    limits: Arc<Mutex<Vec<u64>>>,
}

impl Adapter for FakePwm {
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
        self.limits.lock().unwrap().push(until.as_ps());
        match self.step {
            0 if until.as_ps() >= 100 => {
                self.step = 1;
                self.now = SimTime::from_ps(100);
                Ok(Stop::Pwm(PwmEvent {
                    time: self.now,
                    channel: "ledc0".to_string(),
                    pin: "LED".to_string(),
                    period_ps: 40,
                    high_ps: self.high,
                    active_high: true,
                }))
            }
            1 if until.as_ps() >= 500 => {
                self.step = 2;
                self.now = SimTime::from_ps(500);
                Ok(Stop::Event(PinEvent {
                    time: self.now,
                    pin: "LED".to_string(),
                    level: Level::Low,
                }))
            }
            _ => {
                self.now = until.max(self.now);
                Ok(Stop::Reached(until))
            }
        }
    }

    fn caps(&self, _: &str) -> PinCaps {
        PinCaps {
            output: true,
            ..PinCaps::default()
        }
    }

    fn capabilities(&self) -> Vec<String> {
        vec!["pwm".to_string()]
    }
}

fn endpoint(high: u64, engine_caps: &[&str], pin: &str) -> (Endpoint, Arc<Mutex<Vec<u64>>>) {
    let limits = Arc::new(Mutex::new(Vec::new()));
    let adapter = FakePwm {
        pins: vec!["LED".to_string(), "OTHER".to_string()],
        now: SimTime::default(),
        high,
        step: 0,
        limits: Arc::clone(&limits),
    };
    let info = TargetInfo {
        id: "fake".to_string(),
        name: "Fake".to_string(),
        resolution_ps: 1,
        pins: ["LED", "OTHER"]
            .iter()
            .map(|name| PinInfo {
                name: (*name).to_string(),
                modes: vec![Mode::Out],
            })
            .collect(),
    };
    let capabilities = adapter.capabilities();
    let mut endpoint = Endpoint::new(info, Box::new(adapter), capabilities).unwrap();
    endpoint
        .handle(Client::engine_hello((0, 0), engine_caps))
        .unwrap();
    endpoint
        .handle(Message::Pinmap(Pinmap {
            target: "fake".to_string(),
            pins: vec![PinMapping {
                pin: pin.to_string(),
                node: "n".to_string(),
                mode: "out".to_string(),
                thresholds: None,
            }],
        }))
        .unwrap();
    (endpoint, limits)
}

fn edge(t: u64, level: u8) -> Message {
    Message::Edge {
        t,
        pin: "LED".to_string(),
        level,
    }
}

fn stopped(at: u64, reason: StopReason) -> Message {
    Message::Stopped { at, reason }
}

/// Runs `advance` to `until` until the horizon; all messages.
fn run_to(endpoint: &mut Endpoint, until: u64) -> Vec<Message> {
    let mut all = Vec::new();
    loop {
        let (replies, _) = endpoint.handle(Message::Advance { until }).unwrap();
        let done = replies.contains(&stopped(until, StopReason::Horizon));
        all.extend(replies);
        if done {
            return all;
        }
    }
}

#[test]
fn agreed_pwm_is_one_message_until_the_next_edge() {
    let (mut endpoint, _) = endpoint(10, &["pwm"], "LED");
    let all = run_to(&mut endpoint, 1000);
    let pwm = Message::Pwm(Pwm {
        t: 100,
        channel: "ledc0".to_string(),
        pin: "LED".to_string(),
        pin_n: None,
        period_ps: 40,
        high_ps: 10,
        dead_ps: None,
        polarity: Polarity::High,
    });
    assert_eq!(
        all,
        [
            pwm,
            stopped(100, StopReason::Event),
            edge(500, 0),
            stopped(500, StopReason::Event),
            stopped(1000, StopReason::Horizon),
        ]
    );
}

#[test]
fn pwm_without_capability_becomes_edges_until_the_next_edge() {
    let (mut endpoint, limits) = endpoint(10, &[], "LED");
    let all = run_to(&mut endpoint, 1000);
    let mut expected = Vec::new();
    // Rising at 100 + 40 k, falling 10 ps later, up to the plain edge at 500.
    for k in 0..10 {
        let start = 100 + 40 * k;
        expected.push(edge(start, 1));
        expected.push(stopped(start, StopReason::Event));
        expected.push(edge(start + 10, 0));
        expected.push(stopped(start + 10, StopReason::Event));
    }
    expected.push(edge(500, 0));
    expected.push(stopped(500, StopReason::Event));
    expected.push(stopped(1000, StopReason::Horizon));
    assert_eq!(all, expected);
    // The adapter never ran past a PWM edge it does not report itself:
    // first run, same-time check at 100, then up to each PWM edge.
    let limits = limits.lock().unwrap();
    assert_eq!(&limits[..5], [1000, 100, 110, 140, 150]);
}

#[test]
fn pwm_without_capability_at_duty_0_and_100_is_one_edge() {
    for (high, level) in [(0, 0), (40, 1)] {
        let (mut endpoint, _) = endpoint(high, &[], "LED");
        let all = run_to(&mut endpoint, 450);
        assert_eq!(
            all,
            [
                edge(100, level),
                stopped(100, StopReason::Event),
                stopped(450, StopReason::Horizon),
            ],
            "high {high}"
        );
    }
}

#[test]
fn pwm_on_an_unmapped_pin_is_not_sent() {
    let (mut endpoint, _) = endpoint(10, &[], "OTHER");
    let all = run_to(&mut endpoint, 450);
    assert_eq!(all, [stopped(450, StopReason::Horizon)]);
}
