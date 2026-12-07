// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! Version numbers for compatibility checks. One source for the CLI and the
//! protocol `hello`.

/// Version of mspice-emu (all crates share the workspace version).
pub const EMU_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Lowest co-simulation protocol version supported. Protocol version 0 is the
/// draft in MSpice `docs/protocol/DRAFT.md`.
pub const PROTOCOL_MIN: u32 = 0;

/// Highest co-simulation protocol version supported.
pub const PROTOCOL_MAX: u32 = 0;

// Always true while PROTOCOL_MIN is 0; guards later changes.
#[allow(clippy::absurd_extreme_comparisons)]
const _: () = assert!(
    PROTOCOL_MIN <= PROTOCOL_MAX,
    "PROTOCOL_MIN must not be greater than PROTOCOL_MAX"
);

/// One line of JSON for `mspice-emu --version --json`, without newline. Key
/// order is fixed: `name`, `version`, `protocol` (`min`, `max`).
///
/// ```
/// let json = mspice_emu_bridge::version_json();
/// assert!(json.starts_with(r#"{"name":"mspice-emu","version":""#));
/// ```
pub fn version_json() -> String {
    format!(
        r#"{{"name":"mspice-emu","version":"{EMU_VERSION}","protocol":{{"min":{PROTOCOL_MIN},"max":{PROTOCOL_MAX}}}}}"#
    )
}

/// Protocol range as written in the README compatibility table: `N` if
/// `PROTOCOL_MIN` equals `PROTOCOL_MAX`, else `MIN..MAX`.
pub fn protocol_range() -> String {
    if PROTOCOL_MIN == PROTOCOL_MAX {
        PROTOCOL_MIN.to_string()
    } else {
        format!("{PROTOCOL_MIN}..{PROTOCOL_MAX}")
    }
}
