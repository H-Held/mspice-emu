// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

use mspice_emu_bridge::{SimTime, StartOptions, Stop, TARGETS, find_target, start, start_with};

#[test]
// TC-005-1: atmega328p became available (emu#005 R1).
// TC-006-1: was `lists_two_available_and_three_planned_targets`; esp32s3
// is available since emu#006 R1.
// TC-007-1: was `lists_three_available_and_two_planned_targets`; stm32f4
// and stm32g0 are available since emu#007 R1, rtl-verilator (emu#008) is
// the planned target.
// TC-008-2: was `lists_five_available_and_one_planned_target`;
// rtl-verilator is available since emu#008 R1 except on Windows (R8).
fn lists_every_target_and_its_status() {
    let list: Vec<_> = TARGETS.iter().map(|t| (t.id, t.is_available())).collect();
    assert_eq!(
        list,
        [
            ("scripted", true),
            ("esp32s3", true),
            ("atmega328p", true),
            ("stm32f4", true),
            ("stm32g0", true),
            ("rtl-verilator", cfg!(not(windows))),
        ]
    );
}

#[test]
fn finds_target_by_id() {
    let target = find_target("atmega328p").unwrap();
    assert_eq!((target.name, target.emulator), ("ATmega328P", "simavr"));
    assert_eq!(target.needs, ["downloads/simavr/mspice-emu-simavr"]);
    assert_eq!(target.fetch, "avr");
}

#[test]
fn atmega328p_needs_firmware_then_the_build() {
    let error = start("atmega328p").err().unwrap();
    assert_eq!(error.code(), "EMU006");
    assert_eq!(
        error.to_string(),
        "target 'atmega328p' needs '--firmware <file>'"
    );
    // Working folder `bridge/`: the bridge program is not there.
    // TC-008-1: StartOptions got the rtl-verilator fields (emu#008); the
    // rest stays default. Same check as before.
    let options = StartOptions {
        firmware: Some("blink.hex".into()),
        ..StartOptions::default()
    };
    let error = start_with("atmega328p", &options).err().unwrap();
    assert_eq!(error.code(), "EMU008");
    assert_eq!(
        error.to_string(),
        "target 'atmega328p' needs 'downloads/simavr/mspice-emu-simavr'; run scripts/fetch-avr.sh"
    );
}

#[test]
// TC-005-1: atmega328p needs firmware and a build (emu#005 R1, R6).
fn starts_every_available_target_without_files() {
    // Targets that need downloads or firmware: tests/avr.rs in `cli`.
    let available: Vec<_> = TARGETS
        .iter()
        .filter(|t| t.is_available() && t.needs.is_empty())
        .collect();
    assert_eq!(available.len(), 1);
    for target in available {
        let mut adapter = start(target.id).unwrap();
        assert!(!adapter.pins().is_empty(), "{}", target.id);
        assert_eq!(adapter.now(), SimTime::default(), "{}", target.id);
        assert!(matches!(
            adapter.advance(SimTime::from_ps(u64::MAX)),
            Ok(Stop::Event(_))
        ));
    }
}

#[test]
fn rejects_unknown_target() {
    for error in [
        find_target("nope").err().unwrap(),
        start("nope").err().unwrap(),
    ] {
        assert_eq!(error.code(), "EMU001");
        assert_eq!(error.to_string(), "unknown target 'nope'");
    }
}

#[test]
fn rejects_start_of_every_planned_target() {
    let planned: Vec<_> = TARGETS.iter().filter(|t| !t.is_available()).collect();
    // TC-005-1, TC-006-1, TC-007-1. TC-008-2: was 1 on every system;
    // rtl-verilator is planned on Windows only (emu#008 R8), so elsewhere
    // no target is planned (rtl case: test below).
    assert_eq!(planned.len(), usize::from(cfg!(windows)));
    for target in planned {
        let error = start(target.id).err().unwrap();
        assert_eq!(error.code(), "EMU002");
        assert_eq!(
            error.to_string(),
            format!(
                "target '{}' is planned and cannot be started yet",
                target.id
            )
        );
    }
}

#[cfg(not(windows))]
#[test]
fn rtl_verilator_needs_design_pins_and_clock() {
    // TC-008-2: replaces the EMU002 case of rtl-verilator outside Windows.
    let error = start("rtl-verilator").err().unwrap();
    assert_eq!(error.code(), "EMU006");
    assert_eq!(
        error.to_string(),
        "target 'rtl-verilator' needs '--design <file>'"
    );
}
