// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

use mspice_emu_bridge::{Level, PinEvent, PowerEvent, Script, SimTime};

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

#[test]
fn accepts_power_statements() {
    // emu#028: power changes with optional clock and detail.
    let script = Script::parse(
        "pin LED\npower 0 cpu active clock_hz=16000000\nat 5 LED high\n\
         power 5 radio tx detail=tx_power_dbm=20 clock_hz=1\npower 9 cpu idle\n",
    )
    .unwrap();
    let powers: Vec<_> = script.powers().cloned().collect();
    let power = |ps, domain: &str, state: &str, clock_hz, detail: Option<&str>| PowerEvent {
        time: SimTime::from_ps(ps),
        domain: domain.to_string(),
        state: state.to_string(),
        clock_hz,
        detail: detail.map(str::to_string),
    };
    assert_eq!(
        powers,
        [
            power(0, "cpu", "active", Some(16_000_000), None),
            power(5, "radio", "tx", Some(1), Some("tx_power_dbm=20")),
            power(9, "cpu", "idle", None, None),
        ]
    );
    assert_eq!(script.events(), [event(5, "LED", Level::High)]);
}

#[test]
fn rejects_invalid_power_statements() {
    let usage = "expected 'power <time in ps> <domain> <state> [clock_hz=<n>] [detail=<text>]'";
    let cases = [
        ("power 5 cpu", usage.to_string()),
        ("power 5 cpu a clock_hz=1 detail=x y", usage.to_string()),
        ("power x cpu a", "invalid time 'x'".to_string()),
        ("power 5 cpu a clock_hz=0", "invalid clock '0'".to_string()),
        (
            "power 5 cpu a clock_hz=-1",
            "invalid clock '-1'".to_string(),
        ),
        ("power 5 cpu a fast", "invalid option 'fast'".to_string()),
        (
            "power 5 cpu a clock_hz=1 clock_hz=2",
            "invalid option 'clock_hz=2'".to_string(),
        ),
        (
            &format!("power 5 cpu a detail={}", "d".repeat(65)),
            format!("invalid option 'detail={}'", "d".repeat(65)),
        ),
        (
            &format!("power 5 {} a", "a".repeat(33)),
            format!("domain '{}' is longer than 32 bytes", "a".repeat(33)),
        ),
        (
            &format!("power 5 cpu {}", "s".repeat(33)),
            format!("state '{}' is longer than 32 bytes", "s".repeat(33)),
        ),
        (
            "pin A\nat 5 A high\npower 4 cpu idle",
            "time goes backwards: 4 ps after 5 ps".to_string(),
        ),
        (
            "pin A\npower 5 cpu idle\nat 4 A high",
            "time goes backwards: 4 ps after 5 ps".to_string(),
        ),
    ];
    for (text, reason) in cases {
        let error = Script::parse(text).expect_err(text);
        let line = text.lines().count();
        assert_eq!(error.code(), "EMU005", "{text}");
        assert_eq!(
            error.to_string(),
            format!("invalid script, line {line}: {reason}"),
            "{text}"
        );
    }
}
