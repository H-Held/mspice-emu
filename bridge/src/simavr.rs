// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! Target `atmega328p`: the bridge program `mspice-emu-simavr` (simavr,
//! GPL-3.0-or-later, built by `scripts/fetch-avr.sh`) runs as a child
//! process. This side keeps the protocol; the child gets the emulator part
//! as text lines (see `simavr/bridge.c`, [`crate::line_child`]). Times on
//! that pipe are CPU cycles of 16 MHz (62500 ps).

use std::path::Path;

use crate::child::require_files;
use crate::line_child::{LineChild, Wire};
use crate::{Adapter, Error, Level, PinCaps, PowerEvent, SimTime, Stop, UartEvent};

/// Bridge program, relative to the repository root (working folder).
pub const PROGRAM: &str = "downloads/simavr/mspice-emu-simavr";
/// One CPU cycle at 16 MHz.
pub const CYCLE_PS: u64 = 62_500;
/// CPU clock in Hz.
const CLOCK_HZ: u64 = 16_000_000;
/// AVcc and ADC reference in mV.
const AVCC_MV: f64 = 5000.0;

const PINS: [&str; 20] = [
    "PB0", "PB1", "PB2", "PB3", "PB4", "PB5", "PC0", "PC1", "PC2", "PC3", "PC4", "PC5", "PD0",
    "PD1", "PD2", "PD3", "PD4", "PD5", "PD6", "PD7",
];

const WIRE: Wire = Wire {
    program: PROGRAM,
    unit_ps: CYCLE_PS,
    pin_name: str::to_string,
    uart_pin: str::to_string,
};

#[derive(Debug)]
pub struct Simavr {
    child: LineChild,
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

/// Bits of one UART frame: start bit, data bits (5 to 9), parity bit (`E`,
/// `O`; none for `N`), stop bits (1 or 2). Same count as
/// `uart_bits_per_frame` in `simavr/bridge.c` (emu#041). `None`: not of
/// that grammar.
fn bits_per_frame(format: &str) -> Option<u64> {
    let &[data, parity, stop] = format.as_bytes() else {
        return None;
    };
    let data = match data {
        b'5'..=b'9' => u64::from(data - b'0'),
        _ => return None,
    };
    let parity = match parity {
        b'N' => 0,
        b'E' | b'O' => 1,
        _ => return None,
    };
    let stop = match stop {
        b'1' => 1,
        b'2' => 2,
        _ => return None,
    };
    Some(1 + data + parity + stop)
}

/// Bridge lines `uart <cycle> <byte>` of `uart`: byte `n` starts `n` frames
/// after `uart.time`. The protocol decoder admits only valid formats
/// (`P0010`); anything else is an internal error, never a guessed length.
fn uart_lines(uart: &UartEvent) -> Result<Vec<String>, Error> {
    let bits = bits_per_frame(&uart.format).ok_or_else(|| Error::Emulator {
        text: format!("UART input format '{}' is not valid", uart.format),
    })?;
    let frame_ps = bits * 1_000_000_000_000 / uart.baud.max(1);
    Ok(uart
        .data
        .iter()
        .enumerate()
        .map(|(index, byte)| {
            let time = uart.time.as_ps() + index as u64 * frame_ps;
            format!("uart {} {byte}", time / CYCLE_PS)
        })
        .collect())
}

impl Simavr {
    /// Starts the bridge program with `firmware` and waits for `ready`.
    pub fn start(firmware: &Path) -> Result<Self, Error> {
        require_files("atmega328p", "avr", &[Path::new(PROGRAM)])?;
        let mut child = LineChild::start(WIRE, [firmware.as_os_str()], &PINS)?;
        // emu#028: the CPU runs from reset; the program reports the changes.
        child.report_first(PowerEvent::cpu(
            SimTime::default(),
            "active",
            Some(CLOCK_HZ),
        ));
        Ok(Self { child })
    }
}

impl Adapter for Simavr {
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
        vec![
            "power".to_string(),
            "sample".to_string(),
            "uart".to_string(),
        ]
    }

    fn map_adc(&mut self, pins: &[String]) -> Result<(), Error> {
        let mut line = "adc".to_string();
        for pin in pins {
            if let Some(channel) = adc_channel(pin) {
                line.push_str(&format!(" {channel}"));
            }
        }
        self.child.send(&line)
    }

    fn value(&mut self, volts: f64) -> Result<(), Error> {
        self.child.close_sample()?;
        self.child.send(&format!("value {}", adc_millivolts(volts)))
    }

    fn input_edge(&mut self, time: SimTime, pin: &str, level: Level) -> Result<(), Error> {
        self.child.pin_index(pin)?;
        let level = u8::from(level == Level::High);
        let cycle = self.child.units(time);
        self.child.send(&format!("pin {cycle} {pin} {level}"))
    }

    fn input_uart(&mut self, uart: &UartEvent) -> Result<(), Error> {
        for line in uart_lines(uart)? {
            self.child.send(&line)?;
        }
        Ok(())
    }

    fn discard_inputs_after(&mut self, time: SimTime) -> Result<(), Error> {
        let cycle = self.child.units(time);
        self.child.send(&format!("discard {cycle}"))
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

    #[test]
    fn frame_length_counts_start_data_parity_stop() {
        // Protocol formats (DRAFT.md): 8N1 10, 8E1 and 8O1 11, 8N2 11.
        assert_eq!(bits_per_frame("8N1"), Some(10));
        assert_eq!(bits_per_frame("8E1"), Some(11));
        assert_eq!(bits_per_frame("8O1"), Some(11));
        assert_eq!(bits_per_frame("8N2"), Some(11));
        // Rest of the grammar, as uart_bits_per_frame in simavr/bridge.c.
        assert_eq!(bits_per_frame("5N1"), Some(7));
        assert_eq!(bits_per_frame("7N1"), Some(9));
        assert_eq!(bits_per_frame("8E2"), Some(12));
        assert_eq!(bits_per_frame("9O2"), Some(13));
    }

    #[test]
    fn malformed_format_has_no_frame_length() {
        for format in ["", "8X1", "10N1", "4N1", "8N3", "8N0", "8n1", "8N1 ", "8N"] {
            assert_eq!(bits_per_frame(format), None, "{format:?}");
        }
    }

    fn event(format: &str, baud: u64) -> UartEvent {
        UartEvent {
            time: SimTime::from_ps(1_000 * CYCLE_PS),
            pin: "PD0".to_string(),
            baud,
            format: format.to_string(),
            data: vec![65, 66, 67],
        }
    }

    #[test]
    fn input_bytes_are_one_frame_apart() {
        // 9600 baud: 104166666 ps per bit, 1666.67 cycles.
        let cycles = |format| {
            uart_lines(&event(format, 9600))
                .unwrap()
                .iter()
                .map(|line| line.split(' ').nth(1).unwrap().parse::<u64>().unwrap())
                .collect::<Vec<_>>()
        };
        // 8N1: 10 bits = 1041666666 ps = 16666 cycles.
        assert_eq!(cycles("8N1"), [1000, 17666, 34333]);
        // 8N2 and 8E1: 11 bits = 1145833333 ps = 18333 cycles.
        assert_eq!(cycles("8N2"), [1000, 19333, 37666]);
        assert_eq!(cycles("8E1"), cycles("8O1"));
        assert_eq!(cycles("8E1"), cycles("8N2"));
        let lines = uart_lines(&event("8N1", 9600)).unwrap();
        assert_eq!(lines[0], "uart 1000 65");
        assert_eq!(lines[2], "uart 34333 67");
    }

    #[test]
    fn input_with_malformed_format_is_an_error() {
        let error = uart_lines(&event("8X1", 9600)).unwrap_err();
        assert_eq!(error.code(), "EMU015");
        assert_eq!(error.to_string(), "UART input format '8X1' is not valid");
    }
}
