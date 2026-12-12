// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

use std::ffi::OsString;
use std::fmt;
use std::io::Write;

use mspice_emu_bridge::module::find_module;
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
                         esp32s3: --serial tcp:127.0.0.1:<port> adds the USB-UART bridge of the
                         board: pins DTR, RTS (out) for the auto-reset circuit, UART0, upload port
                         esp32, esp32s3: --module <name> runs with the flash and PSRAM of the module;
                         --module or --mem-report <file.json> print the memory report of the firmware
                         (mspice_mem component) at the end, --mem-report also writes it as JSON
                         esp32, esp32s3: --radio <cosim.toml> [--radio-node <id>] adds Wi-Fi on the
                         simulated radio medium ([radio], [[radio.node]], [[radio.ap]])
  modules [--json]       Show the ESP32 and ESP32-S3 module variants and their memory
  mem <elf> --module <name> [--map <file>] [--partitions <file>] [--json]
                         Memory use of an ESP-IDF app per region and in its app partition;
                         default files next to the ELF: <name>.map, partition_table/partition-table.bin
  upload <image> --port <address> [--baud <n>]
                         Write a flash image (offset 0) through the ROM bootloader of a served
                         esp32s3 (its --serial address); default baud 115200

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
    /// Error reported by the serial port of an endpoint (`upload`).
    Remote {
        code: &'static str,
        text: String,
    },
}

impl CliError {
    pub const fn code(&self) -> &'static str {
        match self {
            Self::Bridge(error) => error.code(),
            Self::Arguments(_) | Self::Listen(_) => "EMU006",
            Self::Output(_) => "EMU007",
            Self::Protocol(error) => error.code.as_str(),
            Self::Remote { code, .. } => code,
        }
    }

    pub const fn exit_code(&self) -> u8 {
        match self {
            Self::Arguments(_)
            | Self::Listen(_)
            | Self::Bridge(Error::NeedsFirmware { .. } | Error::RtlOptions { .. }) => 2,
            Self::Bridge(_) | Self::Output(_) | Self::Protocol(_) | Self::Remote { .. } => 1,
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
            Self::Remote { text, .. } => f.write_str(text),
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
        ["modules"] => modules(false, out),
        ["modules", "--json"] => modules(true, out),
        ["mem", options @ ..] => mem(options, out),
        ["upload", options @ ..] => upload(options, out),
        ["demo", "--target", _, extra, ..]
        | ["modules", "--json", extra, ..]
        | [
            "--help" | "--version" | "list-targets" | "demo" | "modules",
            extra,
            ..,
        ] => Err(CliError::Arguments(format!(
            "unexpected argument '{extra}'"
        ))),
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
    let mut serial = None;
    let mut module = None;
    let mut mem_report = None;
    let mut radio = None;
    let mut radio_node = None;
    let mut rest = options.iter();
    while let Some(option) = rest.next() {
        let slot = match *option {
            "--module" => &mut module,
            "--mem-report" => &mut mem_report,
            "--target" => &mut target,
            "--listen" => &mut listen,
            "--encoding" => &mut encoding,
            "--firmware" => &mut firmware,
            "--design" => &mut design,
            "--pins" => &mut pins,
            "--clock-hz" => &mut clock_hz,
            "--serial" => &mut serial,
            "--radio" => &mut radio,
            "--radio-node" => &mut radio_node,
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
    let module = module.map(find_module).transpose()?;
    let serial = match serial {
        None => None,
        Some(address) => Some(serial_port(address, target, out)?),
    };
    if (radio.is_some() || radio_node.is_some()) && !matches!(target, "esp32" | "esp32s3") {
        return Err(CliError::Arguments(format!(
            "'--radio' is for targets esp32 and esp32s3, not '{target}'"
        )));
    }
    let options = StartOptions {
        module,
        firmware: firmware.map(std::path::PathBuf::from),
        design: design.map(std::path::PathBuf::from),
        pins: pins.map(std::path::PathBuf::from),
        clock_hz,
        serial,
        radio: radio.map(std::path::PathBuf::from),
        radio_node: radio_node.map(str::to_string),
    };
    let mut endpoint = Endpoint::for_target_with(target, &options)?;
    let listener = Listener::bind(&spec)
        .map_err(|error| CliError::Listen(format!("cannot listen on '{address}': {error}")))?;
    writeln!(out, "listening on {}", listener.spec())?;
    out.flush()?;
    let end = session::serve(&listener, encoding, &mut endpoint)
        .map_err(|error| CliError::Listen(format!("cannot listen on '{address}': {error}")))?;
    if module.is_some() || mem_report.is_some() {
        run_report(&endpoint, mem_report, out)?;
    }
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

/// Runtime memory report at the end of `serve` (emu#022 R4): text on
/// `out`, JSON into `path`. Targets without a report: nothing.
fn run_report(
    endpoint: &Endpoint,
    path: Option<&str>,
    out: &mut impl Write,
) -> Result<(), CliError> {
    let Some(report) = endpoint.run_report() else {
        return Ok(());
    };
    out.write_all(report.text().as_bytes())?;
    out.flush()?;
    if let Some(path) = path {
        std::fs::write(path, format!("{}\n", report.json())).map_err(|error| {
            CliError::Output(std::io::Error::other(format!("'{path}': {error}")))
        })?;
    }
    Ok(())
}

/// `mspice-emu modules` (emu#022 R1).
fn modules(json: bool, out: &mut impl Write) -> Result<(), CliError> {
    let modules = mspice_emu_bridge::module::modules();
    if json {
        let all: Vec<String> = modules.iter().map(|m| m.json()).collect();
        writeln!(out, "[{}]", all.join(","))?;
        return Ok(());
    }
    let rows: Vec<[String; 7]> = std::iter::once(
        [
            "name", "chip", "sram", "rtc fast", "rtc slow", "psram", "flash",
        ]
        .map(str::to_string),
    )
    .chain(modules.iter().map(|m| {
        [
            m.name.clone(),
            m.chip.to_string(),
            format!("{} KiB", m.sram_kib),
            format!("{} KiB", m.rtc_fast_kib),
            format!("{} KiB", m.rtc_slow_kib),
            match m.psram_mib {
                0 => "none".to_string(),
                mib => format!("{mib} MiB {}", m.psram_mode.as_str()),
            },
            format!("{} MiB", m.flash_mib),
        ]
    }))
    .collect();
    let widths: Vec<usize> = (0..7)
        .map(|c| rows.iter().map(|r| r[c].len()).max().unwrap_or(0) + 2)
        .collect();
    for row in &rows {
        let mut line = String::new();
        for (c, cell) in row.iter().enumerate() {
            if c + 1 == row.len() {
                line.push_str(cell);
            } else {
                line.push_str(&format!("{cell:<width$}", width = widths[c]));
            }
        }
        writeln!(out, "{line}")?;
    }
    Ok(())
}

/// `mspice-emu mem` (emu#022 R3, R5).
fn mem(options: &[&str], out: &mut impl Write) -> Result<(), CliError> {
    let mut elf = None;
    let mut module = None;
    let mut map = None;
    let mut partitions = None;
    let mut json = false;
    let mut rest = options.iter();
    while let Some(option) = rest.next() {
        let slot = match *option {
            "--module" => &mut module,
            "--map" => &mut map,
            "--partitions" => &mut partitions,
            "--json" if !json => {
                json = true;
                continue;
            }
            other if !other.starts_with("--") && elf.is_none() => {
                elf = Some(other);
                continue;
            }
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
    let elf = elf.ok_or_else(|| CliError::Arguments("missing ELF file".to_string()))?;
    let module =
        module.ok_or_else(|| CliError::Arguments("missing option '--module'".to_string()))?;
    let module = find_module(module)?;
    let map = map.map(std::path::Path::new);
    let partitions = partitions.map(std::path::Path::new);
    let report = mspice_emu_bridge::mem::static_report(
        std::path::Path::new(elf),
        module,
        &mspice_emu_bridge::mem::Inputs { map, partitions },
    )?;
    if json {
        writeln!(out, "{}", report.json())?;
    } else {
        out.write_all(report.text().as_bytes())?;
    }
    Ok(())
}

/// Binds the port of `serve --serial` (emu#023) and prints its address.
fn serial_port(
    address: &str,
    target: &str,
    out: &mut impl Write,
) -> Result<std::sync::Arc<std::net::TcpListener>, CliError> {
    if target != "esp32s3" {
        return Err(CliError::Arguments(format!(
            "'--serial' is for target esp32s3, not '{target}'"
        )));
    }
    let Ok(ListenSpec::Tcp(addr)) = ListenSpec::parse(address) else {
        return Err(CliError::Listen(format!(
            "invalid serial address '{address}'; expected tcp:<loopback ip>:<port>"
        )));
    };
    let listener = std::net::TcpListener::bind(addr)
        .map_err(|error| CliError::Listen(format!("cannot listen on '{address}': {error}")))?;
    let bound = listener.local_addr()?;
    writeln!(out, "serial port on tcp:{bound}")?;
    Ok(std::sync::Arc::new(listener))
}

/// `mspice-emu upload` (emu#023 R3): hands the image to the serial port of
/// a served esp32s3 and prints its steps.
fn upload(options: &[&str], out: &mut impl Write) -> Result<(), CliError> {
    let mut image = None;
    let mut port = None;
    let mut baud = None;
    let mut rest = options.iter();
    while let Some(option) = rest.next() {
        let slot = match *option {
            "--port" => &mut port,
            "--baud" => &mut baud,
            other if !other.starts_with("--") && image.is_none() => {
                image = Some(other);
                continue;
            }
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
    let image = image.ok_or_else(|| CliError::Arguments("missing image file".to_string()))?;
    let port = port.ok_or_else(|| CliError::Arguments("missing option '--port'".to_string()))?;
    let baud = match baud {
        None => 115_200,
        Some(text) => text
            .parse::<u64>()
            .ok()
            .filter(|baud| (1200..=5_000_000).contains(baud))
            .ok_or_else(|| {
                CliError::Arguments(format!(
                    "invalid value '{text}' for '--baud'; expected 1200 to 5000000"
                ))
            })?,
    };
    let Ok(ListenSpec::Tcp(addr)) = ListenSpec::parse(port) else {
        return Err(CliError::Arguments(format!(
            "invalid port '{port}'; expected tcp:<loopback ip>:<port>"
        )));
    };
    let data = std::fs::read(image).map_err(|_| Error::UploadImage {
        path: image.to_string(),
    })?;
    let port_error = |text: String| CliError::Bridge(Error::UploadPort { text });
    let stream = std::net::TcpStream::connect(addr)
        .map_err(|error| port_error(format!("cannot connect to '{port}': {error}")))?;
    let mut request = format!(
        "{} {baud} {}\n",
        mspice_emu_bridge::upload::port::HEADER,
        data.len()
    )
    .into_bytes();
    request.extend_from_slice(&data);
    // The endpoint reads the request at its next `advance` and may refuse
    // it before reading it all (EMU052): send from a thread, read here.
    let mut writer = stream
        .try_clone()
        .map_err(|error| port_error(error.to_string()))?;
    std::thread::spawn(move || {
        if writer.write_all(&request).is_ok() {
            let _ = writer.shutdown(std::net::Shutdown::Write);
        }
    });
    writeln!(out, "connected to {port}, {} bytes", data.len())?;
    out.flush()?;
    let reader = std::io::BufReader::new(stream);
    for line in std::io::BufRead::lines(reader) {
        let line = line.map_err(|error| port_error(error.to_string()))?;
        let (word, rest) = line.split_once(' ').unwrap_or((&line, ""));
        match word {
            "step" => {
                let (ps, text) = rest.split_once(' ').unwrap_or((rest, ""));
                writeln!(out, "{} {text}", millis(ps))?;
                out.flush()?;
            }
            "done" => {
                writeln!(out, "{} done", millis(rest))?;
                return Ok(());
            }
            "error" => {
                let (code, text) = rest.split_once(' ').unwrap_or((rest, ""));
                return Err(CliError::Remote {
                    code: remote_code(code),
                    text: text.to_string(),
                });
            }
            _ => return Err(port_error(format!("unexpected answer '{line}'"))),
        }
    }
    Err(port_error(
        "connection closed before the upload ended".to_string(),
    ))
}

/// `<ps>` as `<ms>.<µs> ms` of simulated time.
fn millis(ps: &str) -> String {
    ps.parse::<u64>().map_or_else(
        |_| ps.to_string(),
        |ps| format!("{}.{:03} ms", ps / 1_000_000_000, ps / 1_000_000 % 1000),
    )
}

/// Error codes the serial port sends (anything else: `EMU055`).
fn remote_code(code: &str) -> &'static str {
    ["EMU051", "EMU052", "EMU053", "EMU055"]
        .into_iter()
        .find(|known| *known == code)
        .unwrap_or("EMU055")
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
