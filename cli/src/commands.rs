// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

use std::ffi::OsString;
use std::fmt;
use std::io::Write;

use mspice_emu_bridge::protocol::{Code, Encoding, Endpoint, ProtocolError};
use mspice_emu_bridge::session::{self, SessionEnd};
use mspice_emu_bridge::transport::{ListenSpec, Listener};
use mspice_emu_bridge::{
    EMU_VERSION, Error, SimTime, StartOptions, Stop, TARGETS, Target, start, version_json,
};

const HELP: &str = "\
Usage: mspice-emu <command>

Commands:
  list-targets           Show all targets and their status
  demo [--target <id>]   Run a demo and print its pin events (default: scripted)
  serve --target <id> [--firmware <file>] [--listen <address>] [--encoding cbor|json]
                         Serve one engine over the draft protocol (MSpice docs/protocol/DRAFT.md)
                         firmware: Intel HEX or ELF (atmega328p), flash image (esp32, esp32s3), ELF (stm32f4, stm32g0)
                         rtl_verilator: --design <file.v> --pins <file> --clock-hz <n> instead of --firmware
                         address: tcp:127.0.0.1:<port> (default tcp:127.0.0.1:0),
                         tcp:[::1]:<port>, unix:<path> (not Windows), pipe:<name> (Windows)

Options:
  --help                 Show this help
  --version [--json]     Show the version; --json: name, version and protocol range as JSON
";

const DEMO_END: SimTime = SimTime::from_ps(3_000_000);

#[derive(Debug)]
pub enum CliError {
    Bridge(Error),
    Arguments(String),
    /// `EMU006` without the help hint: listen address problems.
    Listen(String),
    Output(std::io::Error),
    /// Protocol error found here or reported by the engine.
    Protocol(ProtocolError),
}

impl CliError {
    pub const fn code(&self) -> &'static str {
        match self {
            Self::Bridge(error) => error.code(),
            Self::Arguments(_) | Self::Listen(_) => "EMU006",
            Self::Output(_) => "EMU007",
            Self::Protocol(error) => error.code.as_str(),
        }
    }

    pub const fn exit_code(&self) -> u8 {
        match self {
            Self::Arguments(_)
            | Self::Listen(_)
            | Self::Bridge(Error::NeedsFirmware { .. } | Error::RtlOptions { .. }) => 2,
            Self::Bridge(_) | Self::Output(_) | Self::Protocol(_) => 1,
        }
    }
}

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Bridge(error) => error.fmt(f),
            Self::Arguments(reason) => write!(f, "{reason}; see 'mspice-emu --help'"),
            Self::Listen(reason) => f.write_str(reason),
            Self::Output(error) => write!(f, "cannot write output: {error}"),
            Self::Protocol(error) => f.write_str(&error.text),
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
        ["serve", options @ ..] => serve(options, out),
        ["demo", "--target", _, extra, ..]
        | ["--help" | "--version" | "list-targets" | "demo", extra, ..] => Err(
            CliError::Arguments(format!("unexpected argument '{extra}'")),
        ),
        [other, ..] => Err(CliError::Arguments(format!("unknown command '{other}'"))),
    }
}

fn serve(options: &[&str], out: &mut impl Write) -> Result<(), CliError> {
    let mut target = None;
    let mut listen = None;
    let mut encoding = None;
    let mut firmware = None;
    let mut design = None;
    let mut pins = None;
    let mut clock_hz = None;
    let mut rest = options.iter();
    while let Some(option) = rest.next() {
        let slot = match *option {
            "--target" => &mut target,
            "--listen" => &mut listen,
            "--encoding" => &mut encoding,
            "--firmware" => &mut firmware,
            "--design" => &mut design,
            "--pins" => &mut pins,
            "--clock-hz" => &mut clock_hz,
            other => {
                return Err(CliError::Arguments(format!(
                    "unexpected argument '{other}'"
                )));
            }
        };
        if slot.is_some() {
            return Err(CliError::Arguments(format!(
                "unexpected argument '{option}'"
            )));
        }
        let value = rest
            .next()
            .ok_or_else(|| CliError::Arguments(format!("missing value for '{option}'")))?;
        *slot = Some(*value);
    }
    let target =
        target.ok_or_else(|| CliError::Arguments("missing option '--target'".to_string()))?;
    let encoding = match encoding {
        None => Encoding::Cbor,
        Some(text) => Encoding::parse(text).ok_or_else(|| {
            CliError::Arguments(format!("invalid encoding '{text}'; expected cbor or json"))
        })?,
    };
    let address = listen.unwrap_or("tcp:127.0.0.1:0");
    let spec = ListenSpec::parse(address).map_err(CliError::Listen)?;
    let clock_hz = match clock_hz {
        None => None,
        Some(text) => Some(text.parse::<u64>().map_err(|_| {
            CliError::Arguments(format!("invalid value '{text}' for '--clock-hz'"))
        })?),
    };
    let options = StartOptions {
        firmware: firmware.map(std::path::PathBuf::from),
        design: design.map(std::path::PathBuf::from),
        pins: pins.map(std::path::PathBuf::from),
        clock_hz,
    };
    let mut endpoint = Endpoint::for_target_with(target, &options)?;
    let listener = Listener::bind(&spec)
        .map_err(|error| CliError::Listen(format!("cannot listen on '{address}': {error}")))?;
    writeln!(out, "listening on {}", listener.spec())?;
    out.flush()?;
    let end = session::serve(&listener, encoding, &mut endpoint)
        .map_err(|error| CliError::Listen(format!("cannot listen on '{address}': {error}")))?;
    match end {
        SessionEnd::Done => Ok(()),
        SessionEnd::Sent(error) => Err(CliError::Protocol(error)),
        SessionEnd::PeerError { code, text } => Err(CliError::Protocol(ProtocolError {
            // The decoder accepts only known codes.
            code: Code::parse(&code).unwrap_or(Code::P0004),
            text,
        })),
        SessionEnd::Lost => Err(CliError::Bridge(Error::ConnectionLost)),
        SessionEnd::Adapter(error) => Err(CliError::Bridge(error)),
    }
}

fn list_targets(out: &mut impl Write) -> Result<(), CliError> {
    // Columns as wide as their longest entry plus two spaces (emu#007:
    // `rtl_verilator` is longer than the old fixed id column).
    let width = |field: fn(&Target) -> &'static str, title: &str| {
        TARGETS
            .iter()
            .map(|target| field(target).len())
            .chain([title.len()])
            .max()
            .unwrap_or(0)
            + 2
    };
    let id = width(|target| target.id, "id");
    let name = width(|target| target.name, "name");
    let emulator = width(|target| target.emulator, "emulator");
    writeln!(
        out,
        "{:<id$}{:<name$}{:<emulator$}status",
        "id", "name", "emulator"
    )?;
    for target in TARGETS {
        let status = target.status();
        writeln!(
            out,
            "{:<id$}{:<name$}{:<emulator$}{status}",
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
            Stop::Uart(uart) => {
                writeln!(
                    out,
                    "{}  {:<width$}  uart {:?}",
                    uart.time, uart.pin, uart.data
                )?;
            }
            Stop::Pwm(pwm) => {
                writeln!(
                    out,
                    "{}  {:<width$}  pwm {} ps, high {} ps",
                    pwm.time, pwm.pin, pwm.period_ps, pwm.high_ps
                )?;
            }
            Stop::Sample(request) => {
                return Err(CliError::Bridge(Error::Emulator {
                    text: format!(
                        "demo cannot answer the ADC sample on '{}'; use 'serve'",
                        request.pin
                    ),
                }));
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
