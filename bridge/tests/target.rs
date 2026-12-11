// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

use mspice_emu_bridge::{SimTime, StartOptions, Stop, TARGETS, find_target, start, start_with};

#[test]
// TC-005-1: atmega328p became available (emu#005 R1).
// TC-006-1: was `lists_two_available_and_three_planned_targets`; esp32s3
// is available since emu#006 R1.
// TC-007-1: was `lists_three_available_and_two_planned_targets`; stm32f4
// and stm32g0 are available since emu#007 R1, rtl_verilator (emu#008) is
// the planned target.
// TC-008-2: was `lists_five_available_and_one_planned_target`;
// rtl_verilator is available since emu#008 R1 on Linux only (R8, decision
// 2026-12-09-008 point 3).
// TC-021-1: new target esp32 (emu#021 R1), listed before esp32s3.
fn lists_every_target_and_its_status() {
    let list: Vec<_> = TARGETS.iter().map(|t| (t.id, t.is_available())).collect();
    assert_eq!(
        list,
        [
            ("scripted", true),
            ("esp32", true),
            ("esp32s3", true),
            ("atmega328p", true),
            ("stm32f4", true),
            ("stm32g0", true),
            ("rtl_verilator", cfg!(target_os = "linux")),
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
    // TC-008-1: StartOptions got the rtl_verilator fields (emu#008); the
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
    // rtl_verilator is planned on Windows and macOS (emu#008 R8), so on
    // Linux no target is planned (rtl case: test below).
    assert_eq!(planned.len(), usize::from(!cfg!(target_os = "linux")));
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

#[cfg(target_os = "linux")]
#[test]
fn rtl_verilator_needs_design_pins_and_clock() {
    // TC-008-2: replaces the EMU002 case of rtl_verilator on Linux.
    let error = start("rtl_verilator").err().unwrap();
    assert_eq!(error.code(), "EMU006");
    assert_eq!(
        error.to_string(),
        "target 'rtl_verilator' needs '--design <file>'"
    );
}

/// DRAFT.md: a target id holds only `a`-`z`, `0`-`9` and `_`.
fn draft_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

#[test]
fn target_ids_follow_the_draft_rule() {
    // Decision 2026-12-09-008 point 6B: list id = wire id, so every list id
    // must already be a valid wire id.
    for target in TARGETS {
        assert!(draft_id(target.id), "{}", target.id);
    }
    assert!(!draft_id("rtl-verilator"));
    assert!(!draft_id("RTL"));
    assert!(!draft_id(""));
}

#[cfg(target_os = "linux")]
#[test]
fn rtl_names_missing_system_programs() {
    // emu#018 R9: perl, make and g++ must be in PATH for rtl_verilator.
    let rtl = mspice_emu_bridge::TARGETS
        .iter()
        .find(|target| target.id == "rtl_verilator")
        .unwrap();
    let dir = std::env::temp_dir().join(format!("mspice-emu-tools-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = std::ffi::OsString::from(&dir);
    assert_eq!(rtl.missing_tools_in(Some(&path)), ["perl", "make", "g++"]);
    std::fs::write(dir.join("perl"), "").unwrap();
    std::fs::write(dir.join("g++"), "").unwrap();
    assert_eq!(rtl.missing_tools_in(Some(&path)), ["make"]);
    std::fs::write(dir.join("make"), "").unwrap();
    assert!(rtl.missing_tools_in(Some(&path)).is_empty());
    assert_eq!(rtl.missing_tools_in(None), ["perl", "make", "g++"]);
    // Other targets need no system program.
    for target in mspice_emu_bridge::TARGETS
        .iter()
        .filter(|t| t.id != "rtl_verilator")
    {
        assert!(target.missing_tools_in(None).is_empty(), "{}", target.id);
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn esp32_has_no_serial_port_but_esp32s3_takes_it() {
    // emu#021 with emu#023: `--serial` (USB-UART bridge) is esp32s3 only.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let options = StartOptions {
        firmware: Some("blink.bin".into()),
        serial: Some(std::sync::Arc::new(listener)),
        ..StartOptions::default()
    };
    let error = start_with("esp32", &options).err().unwrap();
    assert_eq!(error.code(), "EMU055");
    assert_eq!(
        error.to_string(),
        "serial port: target 'esp32' has no USB-UART bridge; '--serial' is for esp32s3"
    );
    // Positive: esp32s3 gets past the serial check (working folder
    // `bridge/`: then the QEMU build is missing, EMU008).
    let error = start_with("esp32s3", &options).err().unwrap();
    assert_eq!(error.code(), "EMU008");
}
