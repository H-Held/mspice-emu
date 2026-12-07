// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

// clippy.toml covers only test functions, not their helpers.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::path::Path;

/// The repository itself passes the hygiene check, so `cargo test
/// --workspace` enforces it.
#[test]
fn repository_passes_hygiene_check() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let (code, stdout, stderr) = common::check(&root);
    assert!(
        code == Some(0) && stderr.is_empty(),
        "hygiene check of the repository failed (exit {code:?}):\n{stderr}"
    );
    assert!(stdout.starts_with("hygiene: ok ("), "{stdout}");
}
