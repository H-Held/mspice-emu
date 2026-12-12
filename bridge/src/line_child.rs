// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! Emulator program as a child process that speaks the line protocol of
//! `simavr/bridge.c` and `qemu/hooks/mspice_emu_core.h`: commands on stdin,
//! answers on stdout, one per line. Shared by the simavr and QEMU targets;
//! they differ in the time unit on the pipe and in the pin fields.
//!
//! Answers to `run` (times in units of [`Wire::unit_ps`]):
//!
//! ```text
//! edge <t> <pin> <0|1>
//! pwm <t> <channel> <pin> <period_ps> <high_ps> <1|0>
//! uart <t> <pin> <bit time in units> <format> <byte>
//! sample <t> <pin>
//! power <t> <domain> <state> <clock_hz, 0: none> [<detail>]
//! stopped <t> <event|horizon>
//! log <code> <text>
//! error <code> <text>
//! ```

use std::collections::VecDeque;
use std::ffi::OsStr;
use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::time::{Duration, Instant};

use crate::child::ChildProcess;
use crate::{
    Error, Level, PinEvent, PowerEvent, PwmEvent, SampleRequest, SimTime, Stop, UartEvent,
};

/// How one emulator program writes times and pins.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Wire {
    /// Program path, for messages.
    pub program: &'static str,
    /// ps per time unit on the pipe.
    pub unit_ps: u64,
    /// Pin field of `edge`/`pwm`/`sample` to the pin name.
    pub pin_name: fn(&str) -> String,
    /// Pin field of `uart` to the TX pin name.
    pub uart_pin: fn(&str) -> String,
}

/// How long a child whose output closed may take to exit.
const EXIT_WAIT: Duration = Duration::from_secs(2);

/// Writes one log line of the emulator to stderr.
fn log_line(code: &str, text: &str) {
    eprintln!("warning {code}: {text}");
}

pub(crate) struct LineChild {
    // Dropped last: kills and reaps the child.
    process: ChildProcess,
    // Commands: stdin of the child or a TCP connection (Renode).
    stdin: Box<dyn Write + Send>,
    stdout: BufReader<Box<dyn Read + Send>>,
    wire: Wire,
    pins: Vec<String>,
    levels: Vec<Level>,
    now: SimTime,
    /// Output events of the last run that are not reported yet.
    queue: VecDeque<Stop>,
    /// Horizon of a run that waits for `value`.
    running: Option<SimTime>,
    sample_open: bool,
    /// `ready` was read: an exit is a crash during the run.
    ready: bool,
}

impl std::fmt::Debug for LineChild {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LineChild")
            .field("program", &self.wire.program)
            .field("process", &self.process.id())
            .field("now", &self.now)
            .finish_non_exhaustive()
    }
}

impl LineChild {
    /// Starts `wire.program` with `args` and waits for `ready`.
    pub fn start<I, S>(wire: Wire, args: I, pins: &[&str]) -> Result<Self, Error>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        let (process, stdin, stdout) = ChildProcess::start_piped(Path::new(wire.program), args)?;
        Self::handshake(wire, process, Box::new(stdin), Box::new(stdout), pins)
    }

    /// Starts `wire.program` with `args(port)`; the program connects to
    /// 127.0.0.1:`port` and speaks the protocol there (Renode: its stdin and
    /// stdout belong to the monitor). Waits up to `timeout` for the
    /// connection, then for `ready`.
    pub fn start_connecting(
        wire: Wire,
        args: impl FnOnce(u16) -> Vec<String>,
        pins: &[&str],
        timeout: Duration,
    ) -> Result<Self, Error> {
        let cannot = |reason: String| Error::CannotStart {
            program: wire.program.to_string(),
            reason,
        };
        let listener =
            TcpListener::bind("127.0.0.1:0").map_err(|error| cannot(error.to_string()))?;
        let port = listener
            .local_addr()
            .map_err(|error| cannot(error.to_string()))?
            .port();
        listener
            .set_nonblocking(true)
            .map_err(|error| cannot(error.to_string()))?;
        let mut process = ChildProcess::start_quiet(Path::new(wire.program), args(port))?;
        let end = Instant::now() + timeout;
        let stream = loop {
            match listener.accept() {
                Ok((stream, _)) => break stream,
                Err(error) if error.kind() == ErrorKind::WouldBlock => {
                    process.check_running()?;
                    if Instant::now() >= end {
                        return Err(cannot(format!(
                            "no connection within {} ms",
                            timeout.as_millis()
                        )));
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(error) => return Err(cannot(error.to_string())),
            }
        };
        let setup = stream
            .set_nonblocking(false)
            .and_then(|()| stream.set_nodelay(true))
            .and_then(|()| stream.try_clone());
        let reader = setup.map_err(|error| cannot(error.to_string()))?;
        Self::handshake(wire, process, Box::new(stream), Box::new(reader), pins)
    }

    fn handshake(
        wire: Wire,
        process: ChildProcess,
        stdin: Box<dyn Write + Send>,
        stdout: Box<dyn Read + Send>,
        pins: &[&str],
    ) -> Result<Self, Error> {
        let mut child = Self {
            process,
            stdin,
            stdout: BufReader::new(stdout),
            wire,
            pins: pins.iter().map(|pin| (*pin).to_string()).collect(),
            levels: vec![Level::Low; pins.len()],
            now: SimTime::default(),
            queue: VecDeque::new(),
            running: None,
            sample_open: false,
            ready: false,
        };
        let line = child.read_line()?;
        if line == "ready" {
            child.ready = true;
            Ok(child)
        } else {
            Err(child.unexpected(&line))
        }
    }

    /// Reports `event` before anything of the program (the power state
    /// at reset, emu#028).
    pub fn report_first(&mut self, event: PowerEvent) {
        self.queue.push_front(Stop::Power(event));
    }

    /// `time` in units of the pipe (rounded down).
    pub fn units(&self, time: SimTime) -> u64 {
        time.as_ps() / self.wire.unit_ps
    }

    pub fn send(&mut self, line: &str) -> Result<(), Error> {
        writeln!(self.stdin, "{line}")
            .and_then(|()| self.stdin.flush())
            .map_err(|error| Error::Emulator {
                text: format!("'{}' does not read its input: {error}", self.wire.program),
            })
    }

    /// Next line; `error` lines become errors, `log` lines go to stderr.
    fn read_line(&mut self) -> Result<String, Error> {
        let program = self.wire.program;
        loop {
            let mut line = String::new();
            let count = self
                .stdout
                .read_line(&mut line)
                .map_err(|error| Error::Emulator {
                    text: format!("cannot read from '{program}': {error}"),
                })?;
            if count == 0 {
                // The output closes just before the exit: wait for the code.
                let program = program.to_string();
                return Err(match self.process.wait_exit(EXIT_WAIT) {
                    Some(code) if self.ready => Error::ExitedDuringRun { program, code },
                    Some(code) => Error::ExitedEarly { program, code },
                    None => Error::Emulator {
                        text: format!("'{program}' closed its output"),
                    },
                });
            }
            let line = line.trim_end().to_string();
            if let Some(rest) = line.strip_prefix("log ") {
                let (code, text) = rest.split_once(' ').unwrap_or((rest, ""));
                log_line(code, text);
                continue;
            }
            if let Some(rest) = line.strip_prefix("error ") {
                let (code, text) = rest.split_once(' ').unwrap_or((rest, ""));
                return Err(coded_error(code, text));
            }
            return Ok(line);
        }
    }

    fn unexpected(&self, line: &str) -> Error {
        Error::Emulator {
            text: format!("unexpected line from '{}': '{line}'", self.wire.program),
        }
    }

    fn number<T: std::str::FromStr>(&self, field: Option<&str>, line: &str) -> Result<T, Error> {
        field
            .and_then(|text| text.parse().ok())
            .ok_or_else(|| Error::Emulator {
                text: format!("bad line from '{}': '{line}'", self.wire.program),
            })
    }

    pub fn stopper(&self) -> crate::Stopper {
        self.process.stopper()
    }

    pub fn pins(&self) -> &[String] {
        &self.pins
    }

    pub fn now(&self) -> SimTime {
        self.now
    }

    pub fn pin_index(&self, pin: &str) -> Result<usize, Error> {
        self.pins
            .iter()
            .position(|name| name == pin)
            .ok_or_else(|| Error::UnknownPin {
                pin: pin.to_string(),
            })
    }

    pub fn level(&self, pin: &str) -> Result<Level, Error> {
        Ok(self.levels[self.pin_index(pin)?])
    }

    /// Reads the answer to `run` until `stopped` or `sample`.
    fn finish_run(&mut self, until: SimTime) -> Result<Stop, Error> {
        let unit = self.wire.unit_ps;
        loop {
            let line = self.read_line()?;
            let mut fields = line.split(' ');
            match fields.next() {
                Some("edge") => {
                    let t: u64 = self.number(fields.next(), &line)?;
                    let pin = (self.wire.pin_name)(fields.next().unwrap_or(""));
                    let level = match fields.next() {
                        Some("1") => Level::High,
                        _ => Level::Low,
                    };
                    let index = self.pin_index(&pin)?;
                    self.levels[index] = level;
                    self.queue.push_back(Stop::Event(PinEvent {
                        time: SimTime::from_ps(t * unit),
                        pin,
                        level,
                    }));
                }
                Some("pwm") => {
                    let t: u64 = self.number(fields.next(), &line)?;
                    let channel = fields.next().unwrap_or("").to_string();
                    let pin = (self.wire.pin_name)(fields.next().unwrap_or(""));
                    let period_ps: u64 = self.number(fields.next(), &line)?;
                    let high_ps: u64 = self.number(fields.next(), &line)?;
                    let active_high = fields.next() == Some("1");
                    self.pin_index(&pin)?;
                    self.queue.push_back(Stop::Pwm(PwmEvent {
                        time: SimTime::from_ps(t * unit),
                        channel,
                        pin,
                        period_ps,
                        high_ps,
                        active_high,
                    }));
                }
                Some("uart") => {
                    let t: u64 = self.number(fields.next(), &line)?;
                    let uart = fields.next().unwrap_or("");
                    let units_per_bit: u64 = self.number(fields.next(), &line)?;
                    let format = fields.next().unwrap_or("").to_string();
                    let byte: u8 = self.number(fields.next(), &line)?;
                    let bit_ps = units_per_bit.max(1) * unit;
                    // emu#040: the pins of the routed UART ("3,46"); else
                    // the default pin of the UART number.
                    let pins: Vec<String> = match fields.next() {
                        Some(pins) => pins.split(',').map(self.wire.pin_name).collect(),
                        None => vec![(self.wire.uart_pin)(uart)],
                    };
                    for pin in pins {
                        self.queue.push_back(Stop::Uart(UartEvent {
                            time: SimTime::from_ps(t * unit),
                            pin,
                            baud: (1_000_000_000_000 + bit_ps / 2) / bit_ps,
                            format: format.clone(),
                            data: vec![byte],
                        }));
                    }
                }
                Some("power") => {
                    let t: u64 = self.number(fields.next(), &line)?;
                    let domain = fields.next().unwrap_or("").to_string();
                    let state = fields.next().unwrap_or("").to_string();
                    let clock_hz: u64 = self.number(fields.next(), &line)?;
                    let detail: Vec<&str> = fields.collect();
                    let detail = (!detail.is_empty()).then(|| detail.join(" "));
                    let bad = |text: &str, max: usize| text.is_empty() || text.len() > max;
                    if bad(&domain, 32)
                        || bad(&state, 32)
                        || detail.as_ref().is_some_and(|text| text.len() > 64)
                    {
                        return Err(Error::Emulator {
                            text: format!("bad line from '{}': '{line}'", self.wire.program),
                        });
                    }
                    self.queue.push_back(Stop::Power(PowerEvent {
                        time: SimTime::from_ps(t * unit),
                        domain,
                        state,
                        clock_hz: (clock_hz > 0).then_some(clock_hz),
                        detail,
                    }));
                }
                Some("sample") => {
                    let t: u64 = self.number(fields.next(), &line)?;
                    let pin = (self.wire.pin_name)(fields.next().unwrap_or(""));
                    self.running = Some(until);
                    self.sample_open = true;
                    return Ok(Stop::Sample(SampleRequest {
                        time: SimTime::from_ps(t * unit),
                        pin,
                    }));
                }
                Some("stopped") => {
                    let t: u64 = self.number(fields.next(), &line)?;
                    self.running = None;
                    self.now = match fields.next() {
                        Some("event") => SimTime::from_ps(t * unit),
                        _ => until,
                    };
                    return Ok(self.next_stop(until));
                }
                _ => return Err(self.unexpected(&line)),
            }
        }
    }

    fn next_stop(&mut self, until: SimTime) -> Stop {
        let due = match self.queue.front() {
            Some(Stop::Event(event)) => event.time <= until,
            Some(Stop::Uart(uart)) => uart.time <= until,
            Some(Stop::Pwm(pwm)) => pwm.time <= until,
            Some(Stop::Power(power)) => power.time <= until,
            _ => false,
        };
        match self.queue.pop_front() {
            Some(stop) if due => stop,
            Some(stop) => {
                self.queue.push_front(stop);
                Stop::Reached(until)
            }
            None => Stop::Reached(until),
        }
    }

    /// [`crate::Adapter::advance`].
    pub fn advance(&mut self, until: SimTime) -> Result<Stop, Error> {
        if self.sample_open {
            return Err(Error::Emulator {
                text: "advance while a sample waits for its value".to_string(),
            });
        }
        if let Some(horizon) = self.running {
            return self.finish_run(horizon);
        }
        if !self.queue.is_empty() || until <= self.now {
            return Ok(self.next_stop(until));
        }
        self.send(&format!("run {}", self.units(until)))?;
        self.finish_run(until)
    }

    /// Closes the open sample; `Err` if none is open.
    pub fn close_sample(&mut self) -> Result<(), Error> {
        if !self.sample_open {
            return Err(Error::Emulator {
                text: "no sample is open".to_string(),
            });
        }
        self.sample_open = false;
        Ok(())
    }
}

/// `error <code> <text>` of an emulator program as [`Error`].
fn coded_error(code: &str, text: &str) -> Error {
    match code {
        "EMU011" => Error::Firmware {
            text: text.to_string(),
        },
        "EMU012" => Error::AdcUnmapped {
            channel: adc_channel_of(text),
        },
        "EMU026" => Error::Rtl {
            code: "EMU026",
            text: text.to_string(),
        },
        "EMU016" => Error::AbiMismatch {
            text: text.to_string(),
        },
        "EMU050" => Error::Strapping {
            text: text.to_string(),
        },
        _ => Error::Emulator {
            text: text.to_string(),
        },
    }
}

/// `n` of "ADC channel <n> has no mapped node".
fn adc_channel_of(text: &str) -> u32 {
    text.strip_prefix("ADC channel ")
        .and_then(|rest| rest.split(' ').next())
        .and_then(|n| n.parse().ok())
        .unwrap_or(u32::MAX)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    const SH: Wire = Wire {
        program: "sh",
        unit_ps: 1,
        pin_name: str::to_string,
        uart_pin: str::to_string,
    };

    fn start(script: &str) -> Result<LineChild, Error> {
        LineChild::start(SH, ["-c", script], &["P0"])
    }

    #[test]
    fn exit_after_ready_is_emu010_during_the_run() {
        let mut child = start("echo ready; read line; exit 7").unwrap();
        child.send("run 10").unwrap();
        let error = child.read_line().unwrap_err();
        assert_eq!(error.code(), "EMU010");
        assert_eq!(error.to_string(), "'sh' exited with code 7 during the run");
    }

    #[test]
    fn signal_after_ready_is_emu010_during_the_run() {
        let mut child = start("echo ready; read line; kill -9 $$").unwrap();
        child.send("run 10").unwrap();
        let error = child.read_line().unwrap_err();
        assert_eq!(error.code(), "EMU010");
        assert_eq!(
            error.to_string(),
            "'sh' was ended by a signal during the run"
        );
    }

    #[test]
    fn exit_before_ready_is_emu010_before_the_handshake() {
        let error = start("exit 3").unwrap_err();
        assert_eq!(error.code(), "EMU010");
        assert_eq!(
            error.to_string(),
            "'sh' exited with code 3 before the handshake"
        );
    }

    #[test]
    fn abi_error_line_is_emu016() {
        // R4: the core in the emulator refuses a device model.
        let error =
            start("echo 'error EMU016 ABI version mismatch: device model 2, bridge 1'; exit 1")
                .unwrap_err();
        assert_eq!(error.code(), "EMU016");
        assert_eq!(
            error.to_string(),
            "ABI version mismatch: device model 2, bridge 1"
        );
    }

    const BASH: Wire = Wire {
        program: "bash",
        unit_ps: 1,
        pin_name: str::to_string,
        uart_pin: str::to_string,
    };

    /// `bash -c script` with the port as `$1`; the script talks on fd 3.
    fn connect(script: &str, timeout: Duration) -> Result<LineChild, Error> {
        let script = script.to_string();
        LineChild::start_connecting(
            BASH,
            move |port| vec!["-c".to_string(), script, "x".to_string(), port.to_string()],
            &["P0"],
            timeout,
        )
    }

    #[test]
    fn connecting_child_speaks_the_protocol_over_tcp() {
        // emu#007: Renode connects back instead of using stdin/stdout.
        let mut child = connect(
            "exec 3<>/dev/tcp/127.0.0.1/$1; echo ready >&3; read cmd <&3; \
             echo \"edge 5 P0 1\" >&3; echo 'stopped 5 event' >&3; read cmd <&3",
            Duration::from_secs(10),
        )
        .unwrap();
        let stop = child.advance(SimTime::from_ps(10)).unwrap();
        assert!(matches!(stop, Stop::Event(event) if event.time == SimTime::from_ps(5)));
        assert_eq!(child.level("P0").unwrap(), Level::High);
    }

    #[test]
    fn connecting_child_that_exits_first_is_emu010() {
        let error = connect("exit 4", Duration::from_secs(10)).unwrap_err();
        assert_eq!(error.code(), "EMU010");
        assert_eq!(
            error.to_string(),
            "'bash' exited with code 4 before the handshake"
        );
    }

    #[test]
    fn child_that_never_connects_is_emu009_after_the_timeout() {
        let error = connect("sleep 5", Duration::from_millis(300)).unwrap_err();
        assert_eq!(error.code(), "EMU009");
        assert!(
            error.to_string().ends_with("no connection within 300 ms"),
            "{error}"
        );
    }

    #[test]
    fn power_line_becomes_a_power_stop() {
        // emu#028: domain, state, clock (0: none) and an optional detail.
        let mut child = start(
            "echo ready; read cmd; echo 'power 4 cpu light_sleep 0'; \
             echo 'power 4 radio tx 0 tx_power_dbm=20'; echo 'power 4 cpu active 80000000'; \
             echo 'stopped 4 event'; read cmd; echo 'stopped 10 horizon'; read cmd",
        )
        .unwrap();
        let mut stops = Vec::new();
        for _ in 0..4 {
            stops.push(child.advance(SimTime::from_ps(10)).unwrap());
        }
        let power = |state: &str, domain: &str, clock_hz, detail: Option<&str>| {
            Stop::Power(PowerEvent {
                time: SimTime::from_ps(4),
                domain: domain.to_string(),
                state: state.to_string(),
                clock_hz,
                detail: detail.map(str::to_string),
            })
        };
        assert_eq!(
            stops,
            [
                power("light_sleep", "cpu", None, None),
                power("tx", "radio", None, Some("tx_power_dbm=20")),
                power("active", "cpu", Some(80_000_000), None),
                Stop::Reached(SimTime::from_ps(10)),
            ]
        );
    }

    #[test]
    fn routed_uart_line_gives_one_event_per_pin() {
        // emu#040: pins after the byte; without them the UART number.
        let mut child = start(
            "echo ready; read cmd; \
             echo 'uart 5 1 8 8N1 65 3,46'; echo 'stopped 5 event'; read cmd; \
             echo 'uart 7 1 8 8N1 66'; echo 'stopped 7 event'; read cmd; \
             echo 'stopped 100 horizon'; read cmd",
        )
        .unwrap();
        let mut events = Vec::new();
        while let Stop::Uart(uart) = child.advance(SimTime::from_ps(100)).unwrap() {
            events.push((uart.time.as_ps(), uart.pin, uart.baud, uart.data));
        }
        let baud = 125_000_000_000;
        assert_eq!(
            events,
            [
                (5, "3".to_string(), baud, vec![65]),
                (5, "46".to_string(), baud, vec![65]),
                (7, "1".to_string(), baud, vec![66]),
            ]
        );
    }

    #[test]
    fn power_line_with_an_empty_or_long_field_is_emu015() {
        for line in [
            "power 4 cpu",
            "power 4 cpu active",
            "power 4 cpu active x",
            "power 4 aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa active 0",
            "power 4 cpu sssssssssssssssssssssssssssssssss 0",
            "power 4 radio tx 0 ddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd",
        ] {
            let mut child =
                start(&format!("echo ready; read cmd; echo '{line}'; read cmd")).unwrap();
            let error = child.advance(SimTime::from_ps(10)).unwrap_err();
            assert_eq!(error.code(), "EMU015", "{line}");
            assert_eq!(error.to_string(), format!("bad line from 'sh': '{line}'"));
        }
    }

    #[test]
    fn closed_output_of_a_running_child_is_not_emu010() {
        // Closes stdout, keeps running: no exit code to report.
        let mut child = start("echo ready; exec >&-; sleep 5").unwrap();
        let error = child.read_line().unwrap_err();
        assert_eq!(error.code(), "EMU015");
        assert_eq!(error.to_string(), "'sh' closed its output");
    }
}
