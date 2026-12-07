// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

use std::ffi::OsString;
use std::fmt;
use std::io::Write;

use mspice_emu_bridge::{EMU_VERSION, Error, SimTime, Stop, TARGETS, start, version_json};

const HELP: &str = "\
Usage: mspice-emu <command>

Commands:
  list-targets           Show all targets and their status
  demo [--target <id>]   Run a demo and print its pin events (default: scripted)

Options:
  --help                 Show this help
  --version [--json]     Show the version; --json: name, version and protocol range as JSON
";

const DEMO_END: SimTime = SimTime::from_ps(3_000_000);

#[derive(Debug)]
pub enum CliError {
    Bridge(Error),
    Arguments(String),
    Output(std::io::Error),
}

impl CliError {
    pub const fn code(&self) -> &'static str {
        match self {
            Self::Bridge(error) => error.code(),
            Self::Arguments(_) => "EMU006",
            Self::Output(_) => "EMU007",
        }
    }

    pub const fn exit_code(&self) -> u8 {
        match self {
            Self::Arguments(_) => 2,
            Self::Bridge(_) | Self::Output(_) => 1,
        }
    }
}

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Bridge(error) => error.fmt(f),
            Self::Arguments(reason) => write!(f, "{reason}; see 'mspice-emu --help'"),
            Self::Output(error) => write!(f, "cannot write output: {error}"),
        }
    }
}

impl From<Error> for CliError {
    fn from(error: Error) -> Self {
        Self::Bridge(error)
    }
}

impl From<std::io::Error> for CliError {
    fn from(error: std::io::Error) -> Self {
        Self::Output(error)
    }
}

pub fn run(args: impl Iterator<Item = OsString>, out: &mut impl Write) -> Result<(), CliError> {
    let args = args
        .enumerate()
        .map(|(index, arg)| {
            arg.into_string().map_err(|_| {
                CliError::Arguments(format!("argument {} is not valid Unicode", index + 1))
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        [] => Err(CliError::Arguments("missing command".to_string())),
        ["--help"] => Ok(out.write_all(HELP.as_bytes())?),
        ["--version"] => Ok(writeln!(out, "mspice-emu {EMU_VERSION}")?),
        ["--version", "--json"] => Ok(writeln!(out, "{}", version_json())?),
        ["--version", "--json", extra, ..] => Err(CliError::Arguments(format!(
            "unexpected argument '{extra}'"
        ))),
        ["list-targets"] => list_targets(out),
        ["demo"] => demo("scripted", out),
        ["demo", "--target"] => Err(CliError::Arguments(
            "missing value for '--target'".to_string(),
        )),
        ["demo", "--target", id] => demo(id, out),
        ["demo", "--target", _, extra, ..]
        | ["--help" | "--version" | "list-targets" | "demo", extra, ..] => Err(
            CliError::Arguments(format!("unexpected argument '{extra}'")),
        ),
        [other, ..] => Err(CliError::Arguments(format!("unknown command '{other}'"))),
    }
}

fn list_targets(out: &mut impl Write) -> Result<(), CliError> {
    writeln!(out, "{:<12}{:<26}{:<10}status", "id", "name", "emulator")?;
    for target in TARGETS {
        let status = if target.is_available() {
            "available"
        } else {
            "planned"
        };
        writeln!(
            out,
            "{:<12}{:<26}{:<10}{status}",
            target.id, target.name, target.emulator
        )?;
    }
    Ok(())
}

fn demo(id: &str, out: &mut impl Write) -> Result<(), CliError> {
    let mut adapter = start(id)?;
    let width = adapter.pins().iter().map(String::len).max().unwrap_or(0);
    loop {
        match adapter.advance(DEMO_END)? {
            Stop::Event(event) => {
                writeln!(
                    out,
                    "{}  {:<width$}  {}",
                    event.time, event.pin, event.level
                )?;
            }
            Stop::Reached(time) => return Ok(writeln!(out, "{time}  end")?),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct BrokenOutput;

    impl Write for BrokenOutput {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::Error::other("closed"))
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn writes_to_working_output() {
        let mut out = Vec::new();
        run(["--version".into()].into_iter(), &mut out).unwrap();
        assert_eq!(String::from_utf8(out).unwrap(), "mspice-emu 0.0.0\n");
    }

    #[test]
    fn rejects_broken_output_for_every_command() {
        for command in ["--help", "--version", "list-targets", "demo"] {
            let error = run([command.into()].into_iter(), &mut BrokenOutput).unwrap_err();
            assert_eq!(error.code(), "EMU007", "{command}");
            assert_eq!(error.exit_code(), 1, "{command}");
            assert_eq!(
                error.to_string(),
                "cannot write output: closed",
                "{command}"
            );
        }
    }

    #[cfg(windows)]
    fn not_unicode() -> OsString {
        std::os::windows::ffi::OsStringExt::from_wide(&[0xD800])
    }

    #[cfg(unix)]
    fn not_unicode() -> OsString {
        std::os::unix::ffi::OsStringExt::from_vec(vec![0xFF])
    }

    #[test]
    fn rejects_argument_that_is_not_unicode() {
        let mut out = Vec::new();
        let error = run([not_unicode()].into_iter(), &mut out).unwrap_err();
        assert_eq!(error.code(), "EMU006");
        assert_eq!(error.exit_code(), 2);
        assert_eq!(
            error.to_string(),
            "argument 1 is not valid Unicode; see 'mspice-emu --help'"
        );
        assert!(out.is_empty());
    }
}
