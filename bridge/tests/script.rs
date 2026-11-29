// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

use mspice_emu_bridge::{Level, PinEvent, Script, SimTime};

fn event(ps: u64, pin: &str, level: Level) -> PinEvent {
    PinEvent {
        time: SimTime::from_ps(ps),
        pin: pin.to_string(),
        level,
    }
}

#[test]
fn accepts_pins_events_comments_and_blank_lines() {
    let script = Script::parse(
        "# demo\n\npin LED\npin TX\nat 0 LED high\nat 62500 TX high\nat 62500 LED low\n",
    )
    .unwrap();
    assert_eq!(script.pins(), ["LED", "TX"]);
    assert_eq!(
        script.events(),
        [
            event(0, "LED", Level::High),
            event(62_500, "TX", Level::High),
            event(62_500, "LED", Level::Low),
        ]
    );
}

#[test]
fn accepts_largest_time() {
    let script = Script::parse("pin LED\nat 18446744073709551615 LED high").unwrap();
    assert_eq!(script.events(), [event(u64::MAX, "LED", Level::High)]);
}

#[test]
fn rejects_invalid_scripts_with_line_and_reason() {
    let cases = [
        ("blink LED", 1, "unknown statement 'blink'"),
        ("pin", 1, "expected 'pin <name>'"),
        ("pin A B", 1, "expected 'pin <name>'"),
        ("pin A\npin A", 2, "duplicate pin 'A'"),
        (
            "pin A\nat 5 A",
            2,
            "expected 'at <time in ps> <pin> <low|high>'",
        ),
        (
            "pin A\nat 5 A high now",
            2,
            "expected 'at <time in ps> <pin> <low|high>'",
        ),
        ("pin A\n\nat -5 A high", 3, "invalid time '-5'"),
        (
            "pin A\nat 18446744073709551616 A high",
            2,
            "invalid time '18446744073709551616'",
        ),
        ("pin A\nat 5 B high", 2, "unknown pin 'B'"),
        ("pin A\nat 5 A on", 2, "invalid level 'on'"),
        (
            "pin A\nat 5 A high\nat 4 A low",
            3,
            "time goes backwards: 4 ps after 5 ps",
        ),
    ];
    for (text, line, reason) in cases {
        let error = Script::parse(text).expect_err(text);
        assert_eq!(error.code(), "EMU005", "{text}");
        assert_eq!(
            error.to_string(),
            format!("invalid script, line {line}: {reason}"),
            "{text}"
        );
    }
}
