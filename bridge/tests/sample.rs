// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! Endpoint state `running` with `sample` and `value` (DRAFT.md sections 7,
//! 8, 9.8, 9.9), UART output and inputs (emu#005), with a fake adapter.

// clippy.toml covers only test functions, not their helpers.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod client;

use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use client::{Client, Got, STEP};
use mspice_emu_bridge::protocol::{
    Encoding, Endpoint, Failure, Message, Mode, Outcome, PinInfo, PinMapping, Pinmap, State,
    StopReason, TargetInfo, Uart,
};
use mspice_emu_bridge::session::{self, SessionEnd};
use mspice_emu_bridge::transport::{ListenSpec, Listener};
use mspice_emu_bridge::{Adapter, Error, Level, PinCaps, SampleRequest, SimTime, Stop, UartEvent};

/// What the fake adapter saw.
#[derive(Debug, Default)]
struct Seen {
    volts: Vec<f64>,
    adc: Vec<String>,
    uart_in: Vec<UartEvent>,
    discarded_after: Vec<u64>,
}

/// Samples `A0` at 100 ps, after the value sends byte `volts * 10` on `TX`
/// at 200 ps.
struct FakeAdc {
    pins: Vec<String>,
    now: SimTime,
    step: u8,
    seen: Arc<Mutex<Seen>>,
}

impl Adapter for FakeAdc {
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
        match self.step {
            0 if until.as_ps() >= 100 => {
                self.step = 1;
                self.now = SimTime::from_ps(100);
                Ok(Stop::Sample(SampleRequest {
                    time: self.now,
                    pin: "A0".to_string(),
                }))
            }
            2 if until.as_ps() >= 200 => {
                self.step = 3;
                self.now = SimTime::from_ps(200);
                let volts = self.seen.lock().unwrap().volts[0];
                Ok(Stop::Uart(UartEvent {
                    time: self.now,
                    pin: "TX".to_string(),
                    baud: 9600,
                    format: "8N1".to_string(),
                    data: vec![(volts * 10.0) as u8],
                }))
            }
            1 => Err(Error::Emulator {
                text: "advance while the sample is open".to_string(),
            }),
            _ => {
                self.now = until;
                Ok(Stop::Reached(until))
            }
        }
    }

    fn caps(&self, pin: &str) -> PinCaps {
        PinCaps {
            output: pin == "TX",
            input: pin == "RX" || pin == "BTN",
            adc: pin == "A0",
        }
    }

    fn capabilities(&self) -> Vec<String> {
        vec!["sample".to_string(), "uart".to_string()]
    }

    fn map_adc(&mut self, pins: &[String]) -> Result<(), Error> {
        self.seen.lock().unwrap().adc = pins.to_vec();
        Ok(())
    }

    fn value(&mut self, volts: f64) -> Result<(), Error> {
        self.seen.lock().unwrap().volts.push(volts);
        self.step = 2;
        Ok(())
    }

    fn uart_receiver(&self, pin: &str) -> bool {
        pin == "RX"
    }

    fn input_uart(&mut self, uart: &UartEvent) -> Result<(), Error> {
        self.seen.lock().unwrap().uart_in.push(uart.clone());
        Ok(())
    }

    fn discard_inputs_after(&mut self, time: SimTime) -> Result<(), Error> {
        self.seen.lock().unwrap().discarded_after.push(time.as_ps());
        Ok(())
    }
}

fn fake() -> (Endpoint, Arc<Mutex<Seen>>) {
    let seen = Arc::new(Mutex::new(Seen::default()));
    let adapter = FakeAdc {
        pins: ["A0", "TX", "RX", "BTN"].map(str::to_string).to_vec(),
        now: SimTime::default(),
        step: 0,
        seen: Arc::clone(&seen),
    };
    let info = TargetInfo {
        id: "fake".to_string(),
        name: "Fake".to_string(),
        resolution_ps: 1,
        pins: ["A0", "TX", "RX", "BTN"]
            .iter()
            .map(|pin| {
                let caps = adapter.caps(pin);
                let mut modes = Vec::new();
                if caps.output {
                    modes.push(Mode::Out);
                }
                if caps.input {
                    modes.push(Mode::In);
                }
                if caps.adc {
                    modes.push(Mode::Adc);
                }
                PinInfo {
                    name: (*pin).to_string(),
                    modes,
                }
            })
            .collect(),
    };
    let capabilities = adapter.capabilities();
    (
        Endpoint::new(info, Box::new(adapter), capabilities).unwrap(),
        seen,
    )
}

fn pinmap() -> Message {
    let mapping = |pin: &str, mode: &str| PinMapping {
        pin: pin.to_string(),
        node: format!("n_{pin}"),
        mode: mode.to_string(),
        thresholds: (mode == "in").then_some((0.8, 2.0)),
    };
    Message::Pinmap(Pinmap {
        target: "fake".to_string(),
        pins: vec![
            mapping("A0", "adc"),
            mapping("TX", "out"),
            mapping("RX", "in"),
            mapping("BTN", "in"),
        ],
    })
}

fn mapped() -> (Endpoint, Arc<Mutex<Seen>>) {
    let (mut endpoint, seen) = fake();
    endpoint
        .handle(Client::engine_hello((0, 0), &["sample", "uart"]))
        .unwrap();
    endpoint.handle(pinmap()).unwrap();
    (endpoint, seen)
}

fn value(id: u64, t: u64, pin: &str, volts: f64) -> Message {
    Message::Value {
        id,
        t,
        pin: pin.to_string(),
        volts,
    }
}

fn protocol_error(result: Result<(Vec<Message>, Outcome), Failure>) -> String {
    match result {
        Err(Failure::Protocol(error)) => error.to_string(),
        other => panic!("expected protocol error, got {other:?}"),
    }
}

#[test]
fn sample_waits_for_value_then_the_run_goes_on() {
    let (mut endpoint, seen) = mapped();
    assert_eq!(seen.lock().unwrap().adc, ["A0"]);
    let (replies, _) = endpoint.handle(Message::Advance { until: 1000 }).unwrap();
    assert_eq!(
        replies,
        [Message::Sample {
            id: 0,
            t: 100,
            pin: "A0".to_string()
        }]
    );
    assert_eq!(endpoint.state(), State::Running);
    assert!(endpoint.sample_open());
    let (replies, _) = endpoint.handle(value(0, 100, "A0", 6.5)).unwrap();
    assert_eq!(
        replies,
        [
            Message::Uart(Uart {
                t: 200,
                pin: "TX".to_string(),
                baud: 9600,
                format: "8N1".to_string(),
                data: vec![65],
            }),
            Message::Stopped {
                at: 200,
                reason: StopReason::Event
            }
        ]
    );
    assert_eq!(endpoint.state(), State::Idle);
    assert!(!endpoint.sample_open());
    let seen = seen.lock().unwrap();
    assert_eq!(seen.volts, [6.5]);
    // Early stop: pending inputs after 200 ps are dropped.
    assert_eq!(seen.discarded_after, [200]);
}

#[test]
fn value_must_match_the_open_sample() {
    for (message, text) in [
        (
            value(1, 100, "A0", 1.0),
            "P0010: invalid value for 'id' in 'value': must equal 0",
        ),
        (
            value(0, 101, "A0", 1.0),
            "P0010: invalid value for 't' in 'value': must equal 100",
        ),
        (
            value(0, 100, "RX", 1.0),
            "P0010: invalid value for 'pin' in 'value': must equal A0",
        ),
    ] {
        let (mut endpoint, seen) = mapped();
        endpoint.handle(Message::Advance { until: 1000 }).unwrap();
        assert_eq!(protocol_error(endpoint.handle(message)), text);
        // Rejected: nothing reached the adapter, the sample stays open.
        assert!(seen.lock().unwrap().volts.is_empty());
        assert!(endpoint.sample_open());
    }
}

#[test]
fn value_and_advance_outside_their_state_are_rejected() {
    let (mut endpoint, _) = mapped();
    assert_eq!(
        protocol_error(endpoint.handle(value(0, 100, "A0", 1.0))),
        "P0008: unexpected message 'value' in state 'idle'"
    );
    endpoint.handle(Message::Advance { until: 1000 }).unwrap();
    assert_eq!(
        protocol_error(endpoint.handle(Message::Advance { until: 2000 })),
        "P0008: unexpected message 'advance' in state 'running'"
    );
}

#[test]
fn uart_input_needs_a_receiver_pin() {
    let (mut endpoint, seen) = mapped();
    let uart = |pin: &str| {
        Message::Uart(Uart {
            t: 10,
            pin: pin.to_string(),
            baud: 9600,
            format: "8N1".to_string(),
            data: vec![65, 66],
        })
    };
    endpoint.handle(uart("RX")).unwrap();
    assert_eq!(
        protocol_error(endpoint.handle(uart("BTN"))),
        "P0010: invalid value for 'pin' in 'uart': pin 'BTN' has no UART receiver"
    );
    let seen = seen.lock().unwrap();
    assert_eq!(seen.uart_in.len(), 1);
    assert_eq!(seen.uart_in[0].data, [65, 66]);
    assert_eq!(seen.uart_in[0].time, SimTime::from_ps(10));
}

#[test]
fn missing_value_times_out_with_p0006() {
    let (endpoint, _) = fake();
    let listener = Listener::bind(&ListenSpec::parse("tcp:127.0.0.1:0").unwrap()).unwrap();
    let spec = listener.spec().to_string();
    let mut endpoint = endpoint;
    let handle = thread::spawn(move || session::serve(&listener, Encoding::Json, &mut endpoint));
    let mut client = Client::connect(&spec, Encoding::Json);
    let mut hello = Client::engine_hello((0, 0), &["sample", "uart"]);
    if let Message::Hello(inner) = &mut hello {
        inner.timeout_ms = Some(200);
    }
    client.send(&hello);
    assert!(matches!(client.recv(STEP), Got::Message(Message::Hello(_))));
    client.send(&pinmap());
    client.send(&Message::Advance { until: 1000 });
    assert!(matches!(
        client.recv(STEP),
        Got::Message(Message::Sample { .. })
    ));
    let start = Instant::now();
    let (code, text) = client.expect_error(STEP);
    let waited = start.elapsed();
    assert_eq!(code, "P0006");
    assert_eq!(text, "timeout: no value within 200 ms");
    assert!(waited >= Duration::from_millis(150), "{waited:?}");
    assert!(matches!(
        handle.join().unwrap().unwrap(),
        SessionEnd::Sent(_)
    ));
}

/// Session with `timeout_ms` (`T_REPLY`), run until the open sample of `A0`.
fn session_at_sample(timeout_ms: u64) -> (Client, thread::JoinHandle<std::io::Result<SessionEnd>>) {
    let (endpoint, _) = fake();
    let listener = Listener::bind(&ListenSpec::parse("tcp:127.0.0.1:0").unwrap()).unwrap();
    let spec = listener.spec().to_string();
    let mut endpoint = endpoint;
    let handle = thread::spawn(move || session::serve(&listener, Encoding::Json, &mut endpoint));
    let mut client = Client::connect(&spec, Encoding::Json);
    let mut hello = Client::engine_hello((0, 0), &["sample", "uart"]);
    if let Message::Hello(inner) = &mut hello {
        inner.timeout_ms = Some(timeout_ms);
    }
    client.send(&hello);
    assert!(matches!(client.recv(STEP), Got::Message(Message::Hello(_))));
    client.send(&pinmap());
    client.send(&Message::Advance { until: 1000 });
    assert!(matches!(
        client.recv(STEP),
        Got::Message(Message::Sample { .. })
    ));
    (client, handle)
}

const VALUE_START: &[u8] = br#"{"type":"value","id":0,"#;
const VALUE_REST: &[u8] = b"\"t\":100,\"pin\":\"A0\",\"volts\":6.5}\n";

#[test]
fn value_started_in_time_but_completed_late_is_p0006() {
    // emu#017, DRAFT.md 3.3: `T_REPLY` ends when the next message is
    // received, i.e. its frame is complete. A started frame does not stop it.
    let (mut client, handle) = session_at_sample(200);
    let start = Instant::now();
    thread::sleep(Duration::from_millis(90));
    client.send_raw(VALUE_START);
    let (code, text) = client.expect_error(STEP);
    let waited = start.elapsed();
    assert_eq!(
        (code.as_str(), text.as_str()),
        ("P0006", "timeout: no value within 200 ms")
    );
    // At T_REPLY, not at T_FRAME (1000 ms after the first byte).
    assert!(
        waited >= Duration::from_millis(150) && waited < Duration::from_millis(800),
        "{waited:?}"
    );
    assert!(matches!(
        handle.join().unwrap().unwrap(),
        SessionEnd::Sent(_)
    ));
}

#[test]
fn value_split_but_completed_in_time_is_accepted() {
    // R3: a frame in two parts within `T_REPLY` is one message as before.
    // TC-037-1: `T_REPLY` 800 ms instead of 200 ms (emu#037). The parts go
    // out 30 ms and 90 ms after the sample as before; 200 ms left only
    // 110 ms for a runner that is not scheduled (macos-15 failed once). 800
    // ms is still below `T_FRAME` (1000 ms), so `T_REPLY` stays the deadline
    // that runs while the frame is partial (emu#017).
    let (mut client, handle) = session_at_sample(800);
    thread::sleep(Duration::from_millis(30));
    client.send_raw(VALUE_START);
    thread::sleep(Duration::from_millis(60));
    client.send_raw(VALUE_REST);
    assert!(matches!(client.recv(STEP), Got::Message(Message::Uart(_))));
    assert!(matches!(
        client.recv(STEP),
        Got::Message(Message::Stopped { at: 200, .. })
    ));
    client.send(&Message::Bye(mspice_emu_bridge::protocol::ByeReason::Done));
    let _ = handle.join().unwrap();
}
