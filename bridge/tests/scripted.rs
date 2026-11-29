// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

// clippy.toml covers only test functions, not their helpers.
#![allow(clippy::unwrap_used)]

use mspice_emu_bridge::{Adapter, Level, PinEvent, Script, ScriptedMcu, SimTime, Stop};

fn mcu(script: &str) -> ScriptedMcu {
    ScriptedMcu::new(Script::parse(script).unwrap())
}

fn ps(value: u64) -> SimTime {
    SimTime::from_ps(value)
}

fn event(time: u64, pin: &str, level: Level) -> Stop {
    Stop::Event(PinEvent {
        time: ps(time),
        pin: pin.to_string(),
        level,
    })
}

#[test]
fn advance_reports_events_in_order_and_updates_levels() {
    let mut mcu = mcu("pin A\npin B\nat 10 A high\nat 20 B high\nat 30 A low");
    assert_eq!(mcu.pins(), ["A", "B"]);
    assert_eq!(mcu.level("A"), Ok(Level::Low));
    assert_eq!(mcu.advance(ps(100)), Ok(event(10, "A", Level::High)));
    assert_eq!(mcu.level("A"), Ok(Level::High));
    assert_eq!(mcu.level("B"), Ok(Level::Low));
    assert_eq!(mcu.advance(ps(100)), Ok(event(20, "B", Level::High)));
    assert_eq!(mcu.advance(ps(100)), Ok(event(30, "A", Level::Low)));
    assert_eq!(mcu.level("A"), Ok(Level::Low));
    assert_eq!(mcu.level("B"), Ok(Level::High));
    assert_eq!(mcu.advance(ps(100)), Ok(Stop::Reached(ps(100))));
}

#[test]
fn advance_stops_exactly_at_the_requested_time() {
    let mut mcu = mcu("pin A\nat 10 A high");
    assert_eq!(mcu.advance(ps(9)), Ok(Stop::Reached(ps(9))));
    assert_eq!(mcu.now(), ps(9));
    assert_eq!(mcu.level("A"), Ok(Level::Low));
}

#[test]
fn advance_stops_at_the_first_event() {
    let mut mcu = mcu("pin A\nat 10 A high");
    assert_eq!(mcu.advance(ps(50)), Ok(event(10, "A", Level::High)));
    assert_eq!(mcu.now(), ps(10));
}

#[test]
fn advance_reports_an_event_at_the_requested_time_first() {
    let mut mcu = mcu("pin A\nat 10 A high");
    assert_eq!(mcu.advance(ps(10)), Ok(event(10, "A", Level::High)));
    assert_eq!(mcu.advance(ps(10)), Ok(Stop::Reached(ps(10))));
    assert_eq!(mcu.now(), ps(10));
}

#[test]
fn advance_reports_events_at_the_same_time_one_by_one() {
    let mut mcu = mcu("pin A\npin B\nat 10 B high\nat 10 A high");
    assert_eq!(mcu.advance(ps(10)), Ok(event(10, "B", Level::High)));
    assert_eq!(mcu.level("A"), Ok(Level::Low));
    assert_eq!(mcu.advance(ps(10)), Ok(event(10, "A", Level::High)));
    assert_eq!(mcu.advance(ps(10)), Ok(Stop::Reached(ps(10))));
}

#[test]
fn rejects_unknown_pin_without_changing_state() {
    let mut mcu = mcu("pin A\nat 10 A high");
    mcu.advance(ps(5)).unwrap();
    let error = mcu.level("X").unwrap_err();
    assert_eq!(error.code(), "EMU003");
    assert_eq!(error.to_string(), "unknown pin 'X'");
    assert_eq!(mcu.now(), ps(5));
    assert_eq!(mcu.level("A"), Ok(Level::Low));
}

#[test]
fn rejects_time_going_backwards_without_changing_state() {
    let mut mcu = mcu("pin A\nat 10 A high\nat 20 A low");
    mcu.advance(ps(15)).unwrap();
    mcu.advance(ps(15)).unwrap();
    let error = mcu.advance(ps(14)).unwrap_err();
    assert_eq!(error.code(), "EMU004");
    assert_eq!(
        error.to_string(),
        "time goes backwards: requested 14 ps, current time is 15 ps"
    );
    assert_eq!(mcu.now(), ps(15));
    assert_eq!(mcu.level("A"), Ok(Level::High));
    assert_eq!(mcu.advance(ps(20)), Ok(event(20, "A", Level::Low)));
}
