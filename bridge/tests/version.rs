// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

use mspice_emu_bridge::{EMU_VERSION, PROTOCOL_MAX, PROTOCOL_MIN, protocol_range, version_json};

#[test]
fn version_json_uses_the_constants() {
    assert_eq!(
        version_json(),
        format!(
            "{{\"name\":\"mspice-emu\",\"version\":\"{EMU_VERSION}\",\"protocol\":{{\"min\":{PROTOCOL_MIN},\"max\":{PROTOCOL_MAX}}}}}"
        )
    );
    assert_eq!(EMU_VERSION, env!("CARGO_PKG_VERSION"));
    // Protocol 0 = draft of MSpice docs/protocol/DRAFT.md.
    assert_eq!((PROTOCOL_MIN, PROTOCOL_MAX), (0, 0));
    assert_eq!(protocol_range(), "0");
}

/// Protocol cell of the README row for `version`, or `None`.
fn readme_protocol(readme: &str, version: &str) -> Option<String> {
    let table = readme.split("| mspice-emu | protocol |").nth(1)?;
    table
        .lines()
        .skip(2)
        .take_while(|line| line.starts_with('|'))
        .map(|line| {
            line.trim_matches('|')
                .split('|')
                .map(str::trim)
                .collect::<Vec<_>>()
        })
        .find(|cells| cells.first() == Some(&version))
        .and_then(|cells| cells.get(1).map(|cell| (*cell).to_string()))
}

#[test]
fn readme_table_matches_code() {
    let readme = include_str!("../../README.md");
    let table = readme_protocol(readme, EMU_VERSION).unwrap_or_default();
    let code = protocol_range();
    assert!(
        table == code,
        "README compatibility table says '{table}', code says '{code}'"
    );
}

#[test]
fn readme_table_mismatch_is_detected() {
    let readme = "| mspice-emu | protocol |\n|---|---|\n| 0.0.0 | 1 |\n";
    assert_eq!(readme_protocol(readme, "0.0.0").as_deref(), Some("1"));
    assert_eq!(readme_protocol(readme, "9.9.9"), None);
    assert_ne!(readme_protocol(readme, "0.0.0").as_deref(), Some("0"));
}
