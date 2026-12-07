// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! `mspice-emu-hygiene check <dir>`: licence hygiene check.

use std::ffi::OsString;
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

use mspice_emu_hygiene::{UsageError, check};

const HELP: &str = "\
Usage: mspice-emu-hygiene check <dir>

Checks <dir> for binary files, files over 1048576 bytes, vendor SDK
directories, forbidden licence markers, SPDX headers, simavr separation,
direct downloads in scripts/ and the external programs table in
THIRD_PARTY.md. Findings go to stderr.

Exit codes: 0 clean, 1 findings, 2 usage error.
";

fn see_help(text: &str) -> UsageError {
    UsageError(format!("{text}; see 'mspice-emu-hygiene --help'"))
}

fn parse(args: &[OsString]) -> Result<Option<PathBuf>, UsageError> {
    let lossy = |arg: &OsString| arg.to_string_lossy().into_owned();
    match args {
        [] => Err(see_help("missing command")),
        [flag] if flag == "--help" || flag == "-h" => Ok(None),
        [command] if command == "check" => Err(see_help("missing directory")),
        [command, dir] if command == "check" => Ok(Some(PathBuf::from(dir))),
        [command, _, extra, ..] if command == "check" => {
            Err(see_help(&format!("unexpected argument '{}'", lossy(extra))))
        }
        [command, ..] => Err(see_help(&format!("unknown command '{}'", lossy(command)))),
    }
}

fn main() -> ExitCode {
    // `args_os`, because `args` panics on arguments that are not valid Unicode.
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    // Nothing left to do if stdout or stderr is closed; `println!` would panic.
    let mut stdout = std::io::stdout();
    let mut stderr = std::io::stderr();
    let report = match parse(&args).and_then(|dir| dir.map(|dir| check(&dir)).transpose()) {
        Ok(Some(report)) => report,
        Ok(None) => {
            let _ = stdout.write_all(HELP.as_bytes());
            return ExitCode::SUCCESS;
        }
        Err(error) => {
            let _ = writeln!(stderr, "{error}");
            return ExitCode::from(2);
        }
    };
    if report.findings.is_empty() {
        let _ = writeln!(stdout, "hygiene: ok ({} files)", report.files);
        return ExitCode::SUCCESS;
    }
    for finding in &report.findings {
        let _ = writeln!(stderr, "{finding}");
    }
    ExitCode::from(1)
}
