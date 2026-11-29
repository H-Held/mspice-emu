// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! Command line tool of mspice-emu.

mod commands;

use std::io::Write;
use std::process::ExitCode;

fn main() -> ExitCode {
    // `args_os`, because `args` panics on arguments that are not valid Unicode.
    match commands::run(std::env::args_os().skip(1), &mut std::io::stdout()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            // Nothing left to do if stderr is closed. `eprintln!` would panic.
            let _ = writeln!(std::io::stderr(), "error {}: {error}", error.code());
            ExitCode::from(error.exit_code())
        }
    }
}
