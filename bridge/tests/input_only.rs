// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! Input-only pins in `pinmap` (emu#021, ESP32 GPIO34 to GPIO39): `out` on
//! such a pin is `P0010` with the reason of the adapter, with a fake
//! adapter. The real `esp32` target: `cli/tests/esp32/classic.rs`.

// clippy.toml covers only test functions, not their helpers.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod client;

use client::Client;
use mspice_emu_bridge::protocol::{
    Code, Endpoint, Failure, Message, Mode, PinInfo, PinMapping, Pinmap, State, TargetInfo,
};
use mspice_emu_bridge::{Adapter, Error, Level, PinCaps, SimTime, Stop};

/// `GPIO2` output, `GPIO3` UART input, `GPIO34` input-only without modes.
struct FakeChip {
    pins: Vec<String>,
}

impl Adapter for FakeChip {
    fn pins(&self) -> &[String] {
        &self.pins
    }

    fn now(&self) -> SimTime {
        SimTime::default()
    }

    fn level(&self, _: &str) -> Result<Level, Error> {
        Ok(Level::Low)
    }

    fn advance(&mut self, until: SimTime) -> Result<Stop, Error> {
        Ok(Stop::Reached(until))
    }

    fn caps(&self, pin: &str) -> PinCaps {
        PinCaps {
            output: pin != "GPIO34",
            input: pin == "GPIO3",
            adc: false,
        }
    }

    fn output_refused(&self, pin: &str) -> Option<String> {
        (pin == "GPIO34").then(|| format!("{pin} is input-only on fake"))
    }
}

fn endpoint() -> Endpoint {
    let adapter = FakeChip {
        pins: ["GPIO2", "GPIO3", "GPIO34"].map(String::from).to_vec(),
    };
    let pins = adapter
        .pins()
        .iter()
        .map(|name| {
            let caps = adapter.caps(name);
            let mut modes = Vec::new();
            if caps.output {
                modes.push(Mode::Out);
            }
            if caps.input {
                modes.push(Mode::In);
            }
            PinInfo {
                name: name.clone(),
                modes,
            }
        })
        .collect();
    let info = TargetInfo {
        id: "fake".to_string(),
        name: "Fake".to_string(),
        resolution_ps: 1,
        pins,
    };
    let mut endpoint = Endpoint::new(info, Box::new(adapter), Vec::new()).unwrap();
    endpoint.handle(Client::engine_hello((0, 0), &[])).unwrap();
    endpoint
}

fn pinmap(pins: &[(&str, &str)]) -> Message {
    Message::Pinmap(Pinmap {
        target: "fake".to_string(),
        pins: pins
            .iter()
            .map(|(pin, mode)| PinMapping {
                pin: (*pin).to_string(),
                node: "n".to_string(),
                mode: (*mode).to_string(),
                thresholds: None,
            })
            .collect(),
    })
}

/// Code and text of the protocol error of `pinmap(pins)`; the endpoint
/// stays in `ready` (no mapping taken).
fn refused(pins: &[(&str, &str)]) -> (Code, String) {
    let mut endpoint = endpoint();
    let Err(Failure::Protocol(error)) = endpoint.handle(pinmap(pins)) else {
        panic!("pinmap {pins:?} accepted");
    };
    assert_eq!(endpoint.state(), State::Ready, "{pins:?}");
    (error.code, error.text)
}

#[test]
fn output_on_an_input_only_pin_is_p0010() {
    assert_eq!(
        refused(&[("GPIO34", "out")]),
        (
            Code::P0010,
            "invalid value for 'pin' in 'pinmap': GPIO34 is input-only on fake".to_string()
        )
    );
    // Also after a valid entry.
    assert_eq!(
        refused(&[("GPIO2", "out"), ("GPIO34", "out")]).1,
        "invalid value for 'pin' in 'pinmap': GPIO34 is input-only on fake"
    );
}

#[test]
fn other_modes_and_earlier_checks_keep_their_errors() {
    // `in` is not offered either: the general text, not the output reason.
    assert_eq!(
        refused(&[("GPIO34", "in")]),
        (
            Code::P0010,
            "invalid value for 'pins[0].mode' in 'pinmap': mode 'in' not offered by pin 'GPIO34'"
                .to_string()
        )
    );
    // Draft order: unknown pin names before value checks.
    assert_eq!(
        refused(&[("GPIO34", "out"), ("GPIO40", "out")]),
        (
            Code::P0002,
            "unknown pin 'GPIO40' for target 'fake'".to_string()
        )
    );
    // Mapped twice is found first for the second entry.
    assert_eq!(
        refused(&[("GPIO2", "out"), ("GPIO2", "out")]).1,
        "invalid value for 'pins[1].pin' in 'pinmap': pin 'GPIO2' is mapped twice"
    );
}

#[test]
fn output_and_input_pins_map() {
    let mut endpoint = endpoint();
    endpoint
        .handle(pinmap(&[("GPIO2", "out"), ("GPIO3", "in")]))
        .unwrap();
    assert_eq!(endpoint.state(), State::Idle);
}
