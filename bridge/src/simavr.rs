// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! Target `atmega328p`: the bridge program `mspice-emu-simavr` (simavr,
//! GPL-3.0-or-later, built by `scripts/fetch-avr.sh`) runs as a child
//! process. This side keeps the protocol; the child gets the emulator part
//! as text lines (see `simavr/bridge.c`). Times on that pipe are CPU cycles
//! of 16 MHz (62500 ps).

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{ChildStdin, ChildStdout};

use crate::child::{ChildProcess, require_files};
use crate::{Adapter, Error, Level, PinCaps, PinEvent, SampleRequest, SimTime, Stop, UartEvent};

/// Bridge program, relative to the repository root (working folder).
pub const PROGRAM: &str = "downloads/simavr/mspice-emu-simavr";
/// One CPU cycle at 16 MHz.
pub const CYCLE_PS: u64 = 62_500;
/// AVcc and ADC reference in mV.
const AVCC_MV: f64 = 5000.0;

const PINS: [&str; 20] = [
    "PB0", "PB1", "PB2", "PB3", "PB4", "PB5", "PC0", "PC1", "PC2", "PC3", "PC4", "PC5", "PD0",
    "PD1", "PD2", "PD3", "PD4", "PD5", "PD6", "PD7",
];

/// Writes one log line of the emulator to stderr.
fn log_line(code: &str, text: &str) {
    eprintln!("warning {code}: {text}");
}

pub struct Simavr {
    // Dropped last: kills and reaps the child.
    process: ChildProcess,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    pins: Vec<String>,
    levels: Vec<Level>,
    now: SimTime,
    /// Output events of the last run that are not reported yet.
    queue: VecDeque<Stop>,
    /// Horizon of a run that waits for `value`.
    running: Option<SimTime>,
    sample_open: bool,
}

impl std::fmt::Debug for Simavr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Simavr")
            .field("process", &self.process.id())
            .field("now", &self.now)
            .finish_non_exhaustive()
    }
}

fn adc_channel(pin: &str) -> Option<u32> {
    pin.strip_prefix("PC")
        .and_then(|n| n.parse::<u32>().ok())
        .filter(|n| *n <= 5)
}

/// Engine voltage to the millivolts given to simavr, so that the 10 bit
/// result is the datasheet value `floor(V * 1024 / AVcc)`, saturated to 0
/// and 1023. (simavr computes `mV * 1023 / AVcc`.)
fn adc_millivolts(volts: f64) -> u32 {
    let code = (volts * 1024.0 / (AVCC_MV / 1000.0)).floor();
    let code = if code.is_nan() || code < 0.0 {
        0.0
    } else {
        code.min(1023.0)
    };
    // Smallest mV with floor(mV * 1023 / 5000) == code.
    ((code * AVCC_MV) / 1023.0).ceil() as u32
}

fn bits_per_frame(format: &str) -> u64 {
    match format {
        "8N1" => 10,
        _ => 11,
    }
}

fn number<T: std::str::FromStr>(field: Option<&str>, line: &str) -> Result<T, Error> {
    field
        .and_then(|text| text.parse().ok())
        .ok_or_else(|| Error::Emulator {
            text: format!("bad line from '{PROGRAM}': '{line}'"),
        })
}

impl Simavr {
    /// Starts the bridge program with `firmware` and waits for `ready`.
    pub fn start(firmware: &Path) -> Result<Self, Error> {
        require_files("atmega328p", "avr", &[Path::new(PROGRAM)])?;
        let (process, stdin, stdout) =
            ChildProcess::start_piped(Path::new(PROGRAM), [firmware.as_os_str()])?;
        let mut avr = Self {
            process,
            stdin,
            stdout: BufReader::new(stdout),
            pins: PINS.iter().map(|pin| (*pin).to_string()).collect(),
            levels: vec![Level::Low; PINS.len()],
            now: SimTime::default(),
            queue: VecDeque::new(),
            running: None,
            sample_open: false,
        };
        let line = avr.read_line()?;
        if line == "ready" {
            Ok(avr)
        } else {
            Err(avr.unexpected(&line))
        }
    }

    fn send(&mut self, line: &str) -> Result<(), Error> {
        writeln!(self.stdin, "{line}")
            .and_then(|()| self.stdin.flush())
            .map_err(|error| Error::Emulator {
                text: format!("'{PROGRAM}' does not read its input: {error}"),
            })
    }

    /// Next line; `error` lines become errors, `log` lines go to stderr.
    fn read_line(&mut self) -> Result<String, Error> {
        loop {
            let mut line = String::new();
            let count = self
                .stdout
                .read_line(&mut line)
                .map_err(|error| Error::Emulator {
                    text: format!("cannot read from '{PROGRAM}': {error}"),
                })?;
            if count == 0 {
                self.process.check_running()?;
                return Err(Error::Emulator {
                    text: format!("'{PROGRAM}' closed its output"),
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
                return Err(match code {
                    "EMU011" => Error::Firmware {
                        text: text.to_string(),
                    },
                    "EMU012" => Error::AdcUnmapped {
                        channel: text
                            .strip_prefix("ADC channel ")
                            .and_then(|rest| rest.split(' ').next())
                            .and_then(|n| n.parse().ok())
                            .unwrap_or(u32::MAX),
                    },
                    _ => Error::Emulator {
                        text: text.to_string(),
                    },
                });
            }
            return Ok(line);
        }
    }

    fn unexpected(&self, line: &str) -> Error {
        Error::Emulator {
            text: format!("unexpected line from '{PROGRAM}': '{line}'"),
        }
    }

    fn pin_index(&self, pin: &str) -> Result<usize, Error> {
        self.pins
            .iter()
            .position(|name| name == pin)
            .ok_or_else(|| Error::UnknownPin {
                pin: pin.to_string(),
            })
    }

    /// Reads the answer to `run` until `stopped` or `sample`.
    fn finish_run(&mut self, until: SimTime) -> Result<Stop, Error> {
        loop {
            let line = self.read_line()?;
            let mut fields = line.split(' ');
            match fields.next() {
                Some("edge") => {
                    let cycle: u64 = number(fields.next(), &line)?;
                    let pin = fields.next().unwrap_or("").to_string();
                    let level = match fields.next() {
                        Some("1") => Level::High,
                        _ => Level::Low,
                    };
                    let index = self.pin_index(&pin)?;
                    self.levels[index] = level;
                    self.queue.push_back(Stop::Event(PinEvent {
                        time: SimTime::from_ps(cycle * CYCLE_PS),
                        pin,
                        level,
                    }));
                }
                Some("uart") => {
                    let cycle: u64 = number(fields.next(), &line)?;
                    let pin = fields.next().unwrap_or("").to_string();
                    let cycles_per_bit: u64 = number(fields.next(), &line)?;
                    let format = fields.next().unwrap_or("").to_string();
                    let byte: u8 = number(fields.next(), &line)?;
                    let bit_ps = cycles_per_bit.max(1) * CYCLE_PS;
                    self.queue.push_back(Stop::Uart(UartEvent {
                        time: SimTime::from_ps(cycle * CYCLE_PS),
                        pin,
                        baud: (1_000_000_000_000 + bit_ps / 2) / bit_ps,
                        format,
                        data: vec![byte],
                    }));
                }
                Some("sample") => {
                    let cycle: u64 = number(fields.next(), &line)?;
                    let pin = fields.next().unwrap_or("").to_string();
                    self.running = Some(until);
                    self.sample_open = true;
                    return Ok(Stop::Sample(SampleRequest {
                        time: SimTime::from_ps(cycle * CYCLE_PS),
                        pin,
                    }));
                }
                Some("stopped") => {
                    let cycle: u64 = number(fields.next(), &line)?;
                    self.running = None;
                    self.now = match fields.next() {
                        Some("event") => SimTime::from_ps(cycle * CYCLE_PS),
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
}

impl Adapter for Simavr {
    fn pins(&self) -> &[String] {
        &self.pins
    }

    fn now(&self) -> SimTime {
        self.now
    }

    fn level(&self, pin: &str) -> Result<Level, Error> {
        Ok(self.levels[self.pin_index(pin)?])
    }

    fn advance(&mut self, until: SimTime) -> Result<Stop, Error> {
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
        self.send(&format!("run {}", until.as_ps() / CYCLE_PS))?;
        self.finish_run(until)
    }

    fn resolution_ps(&self) -> u64 {
        CYCLE_PS
    }

    fn caps(&self, pin: &str) -> PinCaps {
        PinCaps {
            output: true,
            input: true,
            adc: adc_channel(pin).is_some(),
        }
    }

    fn uart_receiver(&self, pin: &str) -> bool {
        pin == "PD0"
    }

    fn capabilities(&self) -> Vec<String> {
        vec!["sample".to_string(), "uart".to_string()]
    }

    fn map_adc(&mut self, pins: &[String]) -> Result<(), Error> {
        let mut line = "adc".to_string();
        for pin in pins {
            if let Some(channel) = adc_channel(pin) {
                line.push_str(&format!(" {channel}"));
            }
        }
        self.send(&line)
    }

    fn value(&mut self, volts: f64) -> Result<(), Error> {
        if !self.sample_open {
            return Err(Error::Emulator {
                text: "no sample is open".to_string(),
            });
        }
        self.sample_open = false;
        self.send(&format!("value {}", adc_millivolts(volts)))
    }

    fn input_edge(&mut self, time: SimTime, pin: &str, level: Level) -> Result<(), Error> {
        self.pin_index(pin)?;
        let level = u8::from(level == Level::High);
        self.send(&format!("pin {} {pin} {level}", time.as_ps() / CYCLE_PS))
    }

    fn input_uart(&mut self, uart: &UartEvent) -> Result<(), Error> {
        let frame_ps = bits_per_frame(&uart.format) * 1_000_000_000_000 / uart.baud.max(1);
        for (index, byte) in uart.data.iter().enumerate() {
            let time = uart.time.as_ps() + index as u64 * frame_ps;
            self.send(&format!("uart {} {byte}", time / CYCLE_PS))?;
        }
        Ok(())
    }

    fn discard_inputs_after(&mut self, time: SimTime) -> Result<(), Error> {
        self.send(&format!("discard {}", time.as_ps() / CYCLE_PS))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adc_voltage_gives_datasheet_code() {
        // simavr: code = floor(mV * 1023 / 5000)
        let code = |volts: f64| u64::from(adc_millivolts(volts)) * 1023 / 5000;
        assert_eq!(code(2.5), 512);
        assert_eq!(code(0.0), 0);
        assert_eq!(code(5.0), 1023);
        assert_eq!(code(5.5), 1023);
        assert_eq!(code(-1.0), 0);
        assert_eq!(code(f64::NAN), 0);
        assert_eq!(code(4.995), 1022);
    }

    #[test]
    fn adc_pins_are_port_c_0_to_5() {
        assert_eq!(adc_channel("PC0"), Some(0));
        assert_eq!(adc_channel("PC5"), Some(5));
        assert_eq!(adc_channel("PC6"), None);
        assert_eq!(adc_channel("PB0"), None);
    }
}
