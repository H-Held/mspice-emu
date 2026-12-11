// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! emu#015: a `Sample` that follows output events in the same advance is sent
//! to the engine, and the run goes on after the `value` (fake adapter).

// clippy.toml covers only test functions, not their helpers.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod client;

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use client::Client;
use mspice_emu_bridge::protocol::{
    Endpoint, Message, Mode, PinInfo, PinMapping, Pinmap, State, StopReason, TargetInfo, Uart,
};
use mspice_emu_bridge::{Adapter, Error, Level, PinCaps, SampleRequest, SimTime, Stop, UartEvent};

/// What the fake adapter saw.
#[derive(Debug, Default)]
struct Seen {
    volts: Vec<f64>,
    discarded_after: Vec<u64>,
}

/// One scripted stop of `advance`.
#[derive(Clone, Copy)]
enum Step {
    /// Byte on `TX` at the time.
    Tx(u64, u8),
    /// Sample of `A0` at the time.
    Sample(u64),
}

/// Plays its script, then reaches every `until`. `advance` with an open
/// sample is an error, as in the real adapters.
struct Scripted {
    pins: Vec<String>,
    now: SimTime,
    script: VecDeque<Step>,
    open: bool,
    seen: Arc<Mutex<Seen>>,
}

impl Adapter for Scripted {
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
        if self.open {
            return Err(Error::Emulator {
                text: "advance while the sample is open".to_string(),
            });
        }
        let due = |step: &Step| match *step {
            Step::Tx(t, _) | Step::Sample(t) => t <= until.as_ps(),
        };
        match self.script.front().copied().filter(due) {
            Some(Step::Tx(t, byte)) => {
                self.script.pop_front();
                self.now = SimTime::from_ps(t);
                Ok(Stop::Uart(UartEvent {
                    time: self.now,
                    pin: "TX".to_string(),
                    baud: 9600,
                    format: "8N1".to_string(),
                    data: vec![byte],
                }))
            }
            Some(Step::Sample(t)) => {
                self.script.pop_front();
                self.now = SimTime::from_ps(t);
                self.open = true;
                Ok(Stop::Sample(SampleRequest {
                    time: self.now,
                    pin: "A0".to_string(),
                }))
            }
            None => {
                self.now = until;
                Ok(Stop::Reached(until))
            }
        }
    }

    fn caps(&self, pin: &str) -> PinCaps {
        PinCaps {
            output: pin == "TX",
            input: false,
            adc: pin == "A0",
        }
    }

    fn capabilities(&self) -> Vec<String> {
        vec!["sample".to_string(), "uart".to_string()]
    }

    fn map_adc(&mut self, _: &[String]) -> Result<(), Error> {
        Ok(())
    }

    fn value(&mut self, volts: f64) -> Result<(), Error> {
        self.seen.lock().unwrap().volts.push(volts);
        self.open = false;
        Ok(())
    }

    fn discard_inputs_after(&mut self, time: SimTime) -> Result<(), Error> {
        self.seen.lock().unwrap().discarded_after.push(time.as_ps());
        Ok(())
    }
}

fn endpoint(script: &[Step]) -> (Endpoint, Arc<Mutex<Seen>>) {
    let seen = Arc::new(Mutex::new(Seen::default()));
    let adapter = Scripted {
        pins: ["A0", "TX"].map(str::to_string).to_vec(),
        now: SimTime::default(),
        script: script.iter().copied().collect(),
        open: false,
        seen: Arc::clone(&seen),
    };
    let info = TargetInfo {
        id: "fake".to_string(),
        name: "Fake".to_string(),
        resolution_ps: 1,
        pins: vec![
            PinInfo {
                name: "A0".to_string(),
                modes: vec![Mode::Adc],
            },
            PinInfo {
                name: "TX".to_string(),
                modes: vec![Mode::Out],
            },
        ],
    };
    let capabilities = adapter.capabilities();
    let mut endpoint = Endpoint::new(info, Box::new(adapter), capabilities).unwrap();
    endpoint
        .handle(Client::engine_hello((0, 0), &["sample", "uart"]))
        .unwrap();
    let mapping = |pin: &str, mode: &str| PinMapping {
        pin: pin.to_string(),
        node: format!("n_{pin}"),
        mode: mode.to_string(),
        thresholds: None,
    };
    endpoint
        .handle(Message::Pinmap(Pinmap {
            target: "fake".to_string(),
            pins: vec![mapping("A0", "adc"), mapping("TX", "out")],
        }))
        .unwrap();
    (endpoint, seen)
}

fn tx(t: u64, byte: u8) -> Message {
    Message::Uart(Uart {
        t,
        pin: "TX".to_string(),
        baud: 9600,
        format: "8N1".to_string(),
        data: vec![byte],
    })
}

fn sample(id: u64, t: u64) -> Message {
    Message::Sample {
        id,
        t,
        pin: "A0".to_string(),
    }
}

fn value(id: u64, t: u64, volts: f64) -> Message {
    Message::Value {
        id,
        t,
        pin: "A0".to_string(),
        volts,
    }
}

#[test]
fn sample_after_event_is_sent_and_the_run_goes_on() {
    // R1, R2: event first, then the sample of the same time; after the value
    // the further event of that time, then `stopped` at the event time.
    let (mut endpoint, seen) = endpoint(&[Step::Tx(100, 1), Step::Sample(100), Step::Tx(100, 2)]);
    let (replies, _) = endpoint.handle(Message::Advance { until: 1000 }).unwrap();
    assert_eq!(replies, [tx(100, 1), sample(0, 100)]);
    assert_eq!(endpoint.state(), State::Running);
    assert!(endpoint.sample_open());
    let (replies, _) = endpoint.handle(value(0, 100, 2.5)).unwrap();
    assert_eq!(
        replies,
        [
            tx(100, 2),
            Message::Stopped {
                at: 100,
                reason: StopReason::Event
            }
        ]
    );
    assert_eq!(endpoint.state(), State::Idle);
    assert!(!endpoint.sample_open());
    let seen = seen.lock().unwrap();
    assert_eq!(seen.volts, [2.5]);
    assert_eq!(seen.discarded_after, [100]);
}

#[test]
fn sample_after_event_without_more_events_stops_at_the_event() {
    // The stop reason stays `event` although no event follows the value; the
    // next advance starts after the event time.
    let (mut endpoint, _) = endpoint(&[Step::Tx(100, 7), Step::Sample(100)]);
    let (replies, _) = endpoint.handle(Message::Advance { until: 1000 }).unwrap();
    assert_eq!(replies, [tx(100, 7), sample(0, 100)]);
    let (replies, _) = endpoint.handle(value(0, 100, 1.0)).unwrap();
    assert_eq!(
        replies,
        [Message::Stopped {
            at: 100,
            reason: StopReason::Event
        }]
    );
    let (replies, _) = endpoint.handle(Message::Advance { until: 1000 }).unwrap();
    assert_eq!(
        replies,
        [Message::Stopped {
            at: 1000,
            reason: StopReason::Horizon
        }]
    );
}

#[test]
fn two_samples_after_one_event() {
    // Each sample waits for its own value; ids count on.
    let (mut endpoint, seen) = endpoint(&[
        Step::Tx(100, 1),
        Step::Sample(100),
        Step::Sample(100),
        Step::Tx(100, 3),
    ]);
    let (replies, _) = endpoint.handle(Message::Advance { until: 1000 }).unwrap();
    assert_eq!(replies, [tx(100, 1), sample(0, 100)]);
    let (replies, _) = endpoint.handle(value(0, 100, 1.0)).unwrap();
    assert_eq!(replies, [sample(1, 100)]);
    let (replies, _) = endpoint.handle(value(1, 100, 2.0)).unwrap();
    assert_eq!(
        replies,
        [
            tx(100, 3),
            Message::Stopped {
                at: 100,
                reason: StopReason::Event
            }
        ]
    );
    assert_eq!(seen.lock().unwrap().volts, [1.0, 2.0]);
}

#[test]
fn first_sample_unchanged() {
    // R3: a sample before any event works as before.
    let (mut endpoint, _) = endpoint(&[Step::Sample(50), Step::Tx(80, 9)]);
    let (replies, _) = endpoint.handle(Message::Advance { until: 1000 }).unwrap();
    assert_eq!(replies, [sample(0, 50)]);
    let (replies, _) = endpoint.handle(value(0, 50, 3.0)).unwrap();
    assert_eq!(
        replies,
        [
            tx(80, 9),
            Message::Stopped {
                at: 80,
                reason: StopReason::Event
            }
        ]
    );
}
