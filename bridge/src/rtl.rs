// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! Target `rtl_verilator` (emu#008): a portable Verilog design, simulated by
//! Verilator as its own child program. The design is verilated together
//! with the driver `fpga/driver.cpp` and a generated port table; the
//! program speaks the line protocol of [`crate::line_child`] on
//! stdin/stdout, times in ps.
//!
//! Time: the driver owns the clock port, half period
//! `1e12 / (2 * clock_hz)` ps (only whole ps). Outputs change at clock
//! edges; zero-delay RTL, 2-state (Verilator).
//!
//! Build cache: `downloads/rtl-cache/<key>/`, key from the design, the pins
//! file, the driver and the Verilator build. Files the design includes are
//! not part of the key.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::line_child::{LineChild, Wire};
use crate::{Adapter, Error, Level, PinCaps, SimTime, Stop};

/// Verilator built by `scripts/fetch-verilator.sh`.
pub const PROGRAM: &str = "downloads/verilator/install/bin/verilator";
/// Stamp of the Verilator build (SHA-256 of the source archive).
const STAMP: &str = "downloads/verilator/install/.mspice-sha256";
const CACHE: &str = "downloads/rtl-cache";
const DRIVER: &str = "fpga/driver.cpp";
/// Name of the built driver program in the cache.
const BINARY: &str = "mspice-rtl";
const TARGET: &str = "rtl_verilator";

fn arguments(text: String) -> Error {
    Error::RtlOptions { text }
}

/// Half clock period in ps; only if `1e12 / (2 * hz)` is a whole number.
pub fn half_period_ps(clock_hz: u64) -> Result<u64, Error> {
    let not_whole = || {
        arguments(format!(
            "clock-hz {clock_hz} gives a half period that is not a whole number of ps"
        ))
    };
    let twice = clock_hz.checked_mul(2).ok_or_else(not_whole)?;
    if twice == 0 || 1_000_000_000_000 % twice != 0 {
        return Err(not_whole());
    }
    Ok(1_000_000_000_000 / twice)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    In,
    Out,
    Clock,
}

/// One line of the pins file.
#[derive(Clone, Debug, PartialEq, Eq)]
struct PinLine {
    kind: Kind,
    port: String,
    line: usize,
}

/// Pins file: `in <port>`, `out <port>`, `clock <port>` (exactly one), `#`
/// comments. `EMU006` with `<file>:<line>: <reason>`.
fn parse_pins(file: &str, text: &str) -> Result<Vec<PinLine>, Error> {
    let mut pins: Vec<PinLine> = Vec::new();
    for (index, raw) in text.lines().enumerate() {
        let line = index + 1;
        let bad = |reason: String| arguments(format!("{file}:{line}: {reason}"));
        let content = raw.split('#').next().unwrap_or("").trim();
        if content.is_empty() {
            continue;
        }
        let words: Vec<&str> = content.split_whitespace().collect();
        let [kind, port] = words[..] else {
            return Err(bad(
                "expected 'in <port>', 'out <port>' or 'clock <port>'".to_string()
            ));
        };
        let kind = match kind {
            "in" => Kind::In,
            "out" => Kind::Out,
            "clock" => Kind::Clock,
            other => return Err(bad(format!("unknown kind '{other}'"))),
        };
        let valid = port
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && port.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        if !valid {
            return Err(bad(format!("'{port}' is not a port name")));
        }
        if pins.iter().any(|pin| pin.port == port) {
            return Err(bad(format!("port '{port}' named twice")));
        }
        if kind == Kind::Clock && pins.iter().any(|pin| pin.kind == Kind::Clock) {
            return Err(bad("second 'clock' line; one clock only".to_string()));
        }
        pins.push(PinLine {
            kind,
            port: port.to_string(),
            line,
        });
    }
    if !pins.iter().any(|pin| pin.kind == Kind::Clock) {
        return Err(arguments(format!("{file}: no 'clock' line")));
    }
    Ok(pins)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Direction {
    Input,
    Output,
    Inout,
}

/// Top-level port from the Verilated header.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Port {
    name: String,
    direction: Direction,
    width: u64,
}

/// Ports of `Vtop.h`: `VL_IN8(&name,msb,lsb);`, `VL_OUT16(...)`,
/// `VL_INOUT8(...)`, `VL_INW(&name,msb,lsb,words);`.
fn parse_ports(header: &str) -> Vec<Port> {
    header
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            let (direction, rest) = if let Some(rest) = line.strip_prefix("VL_INOUT") {
                (Direction::Inout, rest)
            } else if let Some(rest) = line.strip_prefix("VL_IN") {
                (Direction::Input, rest)
            } else {
                (Direction::Output, line.strip_prefix("VL_OUT")?)
            };
            let args = rest.split_once('(')?.1.split_once(')')?.0;
            let fields: Vec<&str> = args.split(',').map(str::trim).collect();
            let name = fields.first()?.strip_prefix('&')?.to_string();
            let msb: u64 = fields.get(1)?.parse().ok()?;
            let lsb: u64 = fields.get(2)?.parse().ok()?;
            Some(Port {
                name,
                direction,
                width: msb.abs_diff(lsb) + 1,
            })
        })
        .collect()
}

/// `EMU023`/`EMU024`/`EMU006` for pins that do not fit the design.
fn check_pins(file: &str, pins: &[PinLine], ports: &[Port]) -> Result<(), Error> {
    for pin in pins {
        let Some(port) = ports.iter().find(|port| port.name == pin.port) else {
            return Err(Error::Rtl {
                code: "EMU023",
                text: format!("design has no port '{}'", pin.port),
            });
        };
        if port.direction == Direction::Inout {
            return Err(Error::Rtl {
                code: "EMU024",
                text: format!(
                    "port '{}' is inout; only 1-bit in and out ports are pins",
                    pin.port
                ),
            });
        }
        if port.width != 1 {
            return Err(Error::Rtl {
                code: "EMU024",
                text: format!(
                    "port '{}' is {} bits wide; only 1-bit ports are pins",
                    pin.port, port.width
                ),
            });
        }
        let wanted = match pin.kind {
            Kind::In | Kind::Clock => Direction::Input,
            Kind::Out => Direction::Output,
        };
        if port.direction != wanted {
            let is = if port.direction == Direction::Input {
                "an input"
            } else {
                "an output"
            };
            return Err(arguments(format!(
                "{file}:{}: port '{}' is {is}",
                pin.line, pin.port
            )));
        }
    }
    Ok(())
}

/// C++ port table for `fpga/driver.cpp`.
fn port_table(pins: &[PinLine]) -> String {
    let of = |kind: Kind| -> Vec<&str> {
        pins.iter()
            .filter(|pin| pin.kind == kind)
            .map(|pin| pin.port.as_str())
            .collect()
    };
    let inputs = of(Kind::In);
    let outputs = of(Kind::Out);
    let clock = of(Kind::Clock)[0];
    let names = |list: &[&str]| {
        if list.is_empty() {
            "\"\"".to_string()
        } else {
            list.iter()
                .map(|name| format!("\"{name}\""))
                .collect::<Vec<_>>()
                .join(", ")
        }
    };
    let mut text =
        String::from("// Generated by mspice-emu (bridge/src/rtl.rs) from the pins file.\n");
    text.push_str(&format!("#define MSPICE_CLOCK(top) ((top)->{clock})\n"));
    text.push_str(&format!("#define MSPICE_N_IN {}\n", inputs.len()));
    text.push_str(&format!("#define MSPICE_N_OUT {}\n", outputs.len()));
    text.push_str(&format!(
        "static const char *const mspice_in_names[] = {{{}}};\n",
        names(&inputs)
    ));
    text.push_str(&format!(
        "static const char *const mspice_out_names[] = {{{}}};\n",
        names(&outputs)
    ));
    text.push_str("static inline void mspice_set_in(Vtop *top, int i, int v)\n{\n\tswitch (i) {\n");
    for (index, name) in inputs.iter().enumerate() {
        text.push_str(&format!("\tcase {index}: top->{name} = v; break;\n"));
    }
    text.push_str("\tdefault: (void)top; (void)v; break;\n\t}\n}\n");
    text.push_str("static inline int mspice_get_out(Vtop *top, int i)\n{\n\tswitch (i) {\n");
    for (index, name) in outputs.iter().enumerate() {
        text.push_str(&format!("\tcase {index}: return top->{name} & 1;\n"));
    }
    text.push_str("\tdefault: (void)top; return 0;\n\t}\n}\n");
    text
}

/// FNV-1a, 64 bit: stable cache key (not for security).
fn fnv1a(parts: &[&[u8]]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for part in parts {
        for byte in part.iter().chain(&[0xff]) {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    hash
}

fn absolute(path: &Path) -> Result<PathBuf, Error> {
    std::path::absolute(path).map_err(|error| Error::CannotStart {
        program: PROGRAM.to_string(),
        reason: format!("{}: {error}", path.display()),
    })
}

/// Runs Verilator; `EMU025` with the first `%Error` line (or the first
/// line) of its output if it fails.
fn verilator(args: &[String]) -> Result<(), Error> {
    let output = Command::new(crate::paths::resolve(PROGRAM))
        .args(args)
        .output()
        .map_err(|error| Error::CannotStart {
            program: PROGRAM.to_string(),
            reason: error.to_string(),
        })?;
    if output.status.success() {
        return Ok(());
    }
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stderr),
        String::from_utf8_lossy(&output.stdout)
    );
    let first = text
        .lines()
        .find(|line| line.starts_with("%Error"))
        .or_else(|| text.lines().find(|line| !line.trim().is_empty()))
        .unwrap_or("no output")
        .trim()
        .to_string();
    Err(Error::Rtl {
        code: "EMU025",
        text: format!("design build failed: {first}"),
    })
}

/// Verilates and builds `design` with the driver into a fresh folder, then
/// moves it to `dir` (parallel starts of the same design do not share a
/// half-built folder). Returns the driver program.
fn build(design: &Path, file: &str, pins: &[PinLine], dir: &Path) -> Result<PathBuf, Error> {
    let program = dir.join("obj").join(BINARY);
    let cannot = |error: std::io::Error| Error::CannotStart {
        program: PROGRAM.to_string(),
        reason: format!("{}: {error}", dir.display()),
    };
    if !program.is_file() {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let work = dir.with_extension(format!("tmp-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&work);
        let result = build_in(design, file, pins, &work);
        if let Err(error) = result {
            let _ = fs::remove_dir_all(&work);
            return Err(error);
        }
        if fs::rename(&work, dir).is_err() {
            // Another start finished first: use its build.
            let _ = fs::remove_dir_all(&work);
        }
    }
    // Port check also on a cached build (same design and pins file).
    let header = fs::read_to_string(dir.join("gen").join("Vtop.h")).map_err(cannot)?;
    check_pins(file, pins, &parse_ports(&header))?;
    Ok(program)
}

fn build_in(design: &Path, file: &str, pins: &[PinLine], work: &Path) -> Result<(), Error> {
    let cannot = |error: std::io::Error| Error::CannotStart {
        program: PROGRAM.to_string(),
        reason: format!("{}: {error}", work.display()),
    };
    let generated = work.join("gen");
    let obj = work.join("obj");
    fs::create_dir_all(&obj).map_err(cannot)?;
    let design_dir = design.parent().unwrap_or(Path::new("."));
    let common = |mdir: &Path| {
        vec![
            "--cc".to_string(),
            "--prefix".to_string(),
            "Vtop".to_string(),
            "-Wno-fatal".to_string(),
            "--Mdir".to_string(),
            mdir.display().to_string(),
            format!("-I{}", design_dir.display()),
        ]
    };
    // Pass 1: C++ only, for the port list.
    let mut args = common(&generated);
    args.push(design.display().to_string());
    verilator(&args)?;
    let header = fs::read_to_string(generated.join("Vtop.h")).map_err(cannot)?;
    check_pins(file, pins, &parse_ports(&header))?;
    // Pass 2: model, driver and port table into one program.
    fs::write(obj.join("mspice_ports.h"), port_table(pins)).map_err(cannot)?;
    let driver = absolute(&crate::paths::resolve_source(DRIVER))?;
    let mut args = common(&obj);
    args.extend([
        "--exe".to_string(),
        "--build".to_string(),
        "-j".to_string(),
        "0".to_string(),
        "-CFLAGS".to_string(),
        format!("-I{}", obj.display()),
        "-o".to_string(),
        BINARY.to_string(),
        design.display().to_string(),
        driver.display().to_string(),
    ]);
    verilator(&args)
}

/// Start options of the target.
#[derive(Clone, Debug)]
pub struct RtlOptions<'a> {
    pub design: &'a Path,
    pub pins: &'a Path,
    pub clock_hz: u64,
}

#[derive(Debug)]
pub struct Rtl {
    child: LineChild,
    inputs: Vec<String>,
    outputs: Vec<String>,
}

impl Rtl {
    /// Checks the options, builds the design (or takes it from the cache)
    /// and starts the driver.
    pub fn start(options: &RtlOptions<'_>) -> Result<Self, Error> {
        let half = half_period_ps(options.clock_hz)?;
        let file = options.pins.display().to_string();
        let text = fs::read_to_string(options.pins)
            .map_err(|error| arguments(format!("{file}: cannot read: {error}")))?;
        let pins = parse_pins(&file, &text)?;
        if !crate::paths::resolve(PROGRAM).is_file() {
            return Err(Error::MissingFile {
                target: TARGET.to_string(),
                path: "verilator".to_string(),
                fetch: "verilator".to_string(),
            });
        }
        let design = absolute(options.design)?;
        let source = fs::read(&design).map_err(|error| Error::Rtl {
            code: "EMU025",
            text: format!(
                "design build failed: cannot read '{}': {error}",
                options.design.display()
            ),
        })?;
        let driver =
            fs::read(crate::paths::resolve_source(DRIVER)).map_err(|error| Error::CannotStart {
                program: DRIVER.to_string(),
                reason: error.to_string(),
            })?;
        let stamp = fs::read(crate::paths::resolve(STAMP)).unwrap_or_default();
        let key = fnv1a(&[
            &source,
            text.as_bytes(),
            &driver,
            &stamp,
            design.as_os_str().as_encoded_bytes(),
        ]);
        // Package (emu#018 R7): the program folder may be read-only, the
        // built models go to the user cache folder.
        let cache = match crate::paths::cache_dir().filter(|_| crate::paths::in_package(PROGRAM)) {
            Some(dir) => dir.join("rtl-cache"),
            None => absolute(Path::new(CACHE))?,
        };
        fs::create_dir_all(&cache).map_err(|error| Error::CannotStart {
            program: PROGRAM.to_string(),
            reason: format!("{}: {error}", cache.display()),
        })?;
        let program = build(&design, &file, &pins, &cache.join(format!("{key:016x}")))?;
        let names = |kind: Kind| -> Vec<String> {
            pins.iter()
                .filter(|pin| pin.kind == kind)
                .map(|pin| pin.port.clone())
                .collect()
        };
        let inputs = names(Kind::In);
        let outputs = names(Kind::Out);
        let all: Vec<&str> = outputs.iter().chain(&inputs).map(String::as_str).collect();
        // The driver program lives in the cache, not under a fixed path.
        let program: &'static str = Box::leak(program.display().to_string().into_boxed_str());
        let wire = Wire {
            program,
            unit_ps: 1,
            pin_name: str::to_string,
            uart_pin: str::to_string,
        };
        Ok(Self {
            child: LineChild::start(wire, [half.to_string()], &all)?,
            inputs,
            outputs,
        })
    }
}

impl Adapter for Rtl {
    fn pins(&self) -> &[String] {
        self.child.pins()
    }

    fn stopper(&self) -> Option<crate::Stopper> {
        Some(self.child.stopper())
    }

    fn now(&self) -> SimTime {
        self.child.now()
    }

    fn level(&self, pin: &str) -> Result<Level, Error> {
        self.child.level(pin)
    }

    fn advance(&mut self, until: SimTime) -> Result<Stop, Error> {
        self.child.advance(until)
    }

    fn caps(&self, pin: &str) -> PinCaps {
        PinCaps {
            output: self.outputs.iter().any(|name| name == pin),
            input: self.inputs.iter().any(|name| name == pin),
            adc: false,
        }
    }

    fn input_edge(&mut self, time: SimTime, pin: &str, level: Level) -> Result<(), Error> {
        if !self.inputs.iter().any(|name| name == pin) {
            return Err(Error::UnknownPin {
                pin: pin.to_string(),
            });
        }
        let level = u8::from(level == Level::High);
        self.child
            .send(&format!("pin {} {pin} {level}", time.as_ps()))
    }

    fn discard_inputs_after(&mut self, time: SimTime) -> Result<(), Error> {
        self.child.send(&format!("discard {}", time.as_ps()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_period_is_whole_ps_only() {
        assert_eq!(half_period_ps(50_000_000).unwrap(), 10_000);
        assert_eq!(half_period_ps(100_000_000).unwrap(), 5_000);
        assert_eq!(half_period_ps(500_000_000_000).unwrap(), 1);
        for hz in [12_000_000, 0, 3, u64::MAX] {
            let error = half_period_ps(hz).unwrap_err();
            assert_eq!(error.code(), "EMU006");
            assert_eq!(
                error.to_string(),
                format!("clock-hz {hz} gives a half period that is not a whole number of ps")
            );
        }
    }

    #[test]
    fn pins_file_with_comments_is_parsed() {
        let pins = parse_pins(
            "p.pins",
            "# header\n\nclock clk   # 50 MHz\nin btn\nout led\n  out  led2\n",
        )
        .unwrap();
        let kinds: Vec<_> = pins
            .iter()
            .map(|pin| (pin.kind, pin.port.as_str(), pin.line))
            .collect();
        assert_eq!(
            kinds,
            [
                (Kind::Clock, "clk", 3),
                (Kind::In, "btn", 4),
                (Kind::Out, "led", 5),
                (Kind::Out, "led2", 6)
            ]
        );
    }

    #[test]
    fn bad_pins_lines_are_emu006_with_file_and_line() {
        for (text, expected) in [
            (
                "clock clk\nfoo\n",
                "p.pins:2: expected 'in <port>', 'out <port>' or 'clock <port>'",
            ),
            ("clock clk\nbidir x\n", "p.pins:2: unknown kind 'bidir'"),
            (
                "clock clk\nout led extra\n",
                "p.pins:2: expected 'in <port>', 'out <port>' or 'clock <port>'",
            ),
            ("clock clk\nout 1x\n", "p.pins:2: '1x' is not a port name"),
            (
                "clock clk\nout led\nin led\n",
                "p.pins:3: port 'led' named twice",
            ),
            (
                "clock clk\nclock c2\n",
                "p.pins:2: second 'clock' line; one clock only",
            ),
            ("out led\n", "p.pins: no 'clock' line"),
        ] {
            let error = parse_pins("p.pins", text).unwrap_err();
            assert_eq!(error.code(), "EMU006", "{text}");
            assert_eq!(error.to_string(), expected);
        }
    }

    const HEADER: &str = "\
        // Ports\n\
        VL_IN8(&clk,0,0);\n\
        VL_IN8(&btn,0,0);\n\
        VL_OUT8(&led,0,0);\n\
        VL_OUT8(&data,7,0);\n\
        VL_INOUT8(&io,0,0);\n\
        VL_INW(&wide,99,0,4);\n";

    #[test]
    fn ports_come_from_the_verilated_header() {
        let ports = parse_ports(HEADER);
        let list: Vec<_> = ports
            .iter()
            .map(|port| (port.name.as_str(), port.direction, port.width))
            .collect();
        assert_eq!(
            list,
            [
                ("clk", Direction::Input, 1),
                ("btn", Direction::Input, 1),
                ("led", Direction::Output, 1),
                ("data", Direction::Output, 8),
                ("io", Direction::Inout, 1),
                ("wide", Direction::Input, 100)
            ]
        );
    }

    #[test]
    fn pins_are_checked_against_the_ports() {
        let ports = parse_ports(HEADER);
        let check = |text: &str| {
            let pins = parse_pins("p.pins", text).unwrap();
            check_pins("p.pins", &pins, &ports).map_err(|error| (error.code(), error.to_string()))
        };
        assert_eq!(check("clock clk\nin btn\nout led\n"), Ok(()));
        assert_eq!(
            check("clock clk\nout nosuch\n"),
            Err(("EMU023", "design has no port 'nosuch'".to_string()))
        );
        assert_eq!(
            check("clock clk\nout data\n"),
            Err((
                "EMU024",
                "port 'data' is 8 bits wide; only 1-bit ports are pins".to_string()
            ))
        );
        assert_eq!(
            check("clock clk\nout io\n"),
            Err((
                "EMU024",
                "port 'io' is inout; only 1-bit in and out ports are pins".to_string()
            ))
        );
        assert_eq!(
            check("clock clk\nout btn\n"),
            Err(("EMU006", "p.pins:2: port 'btn' is an input".to_string()))
        );
        assert_eq!(
            check("clock led\n"),
            Err(("EMU006", "p.pins:1: port 'led' is an output".to_string()))
        );
    }

    #[test]
    fn port_table_lists_pins_in_file_order() {
        let pins = parse_pins("p.pins", "clock clk\nout b\nin x\nout a\n").unwrap();
        let table = port_table(&pins);
        assert!(table.contains("#define MSPICE_CLOCK(top) ((top)->clk)\n"));
        assert!(table.contains("mspice_out_names[] = {\"b\", \"a\"};"));
        assert!(table.contains("mspice_in_names[] = {\"x\"};"));
        assert!(table.contains("case 1: return top->a & 1;"));
        let none = port_table(&parse_pins("p.pins", "clock clk\n").unwrap());
        assert!(none.contains("#define MSPICE_N_IN 0\n"));
    }

    #[test]
    fn cache_key_depends_on_every_part() {
        let base = fnv1a(&[b"a", b"b"]);
        assert_eq!(base, fnv1a(&[b"a", b"b"]));
        assert_ne!(base, fnv1a(&[b"ab", b""]));
        assert_ne!(base, fnv1a(&[b"a", b"c"]));
    }
}
