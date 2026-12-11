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

fn bits_per_frame(format: &str) -> u64 {
    match format {
        "8N1" => 10,
        _ => 11,
    }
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
        let frame_ps = bits_per_frame(&uart.format) * 1_000_000_000_000 / uart.baud.max(1);
        for (index, byte) in uart.data.iter().enumerate() {
            let time = uart.time.as_ps() + index as u64 * frame_ps;
            self.child
                .send(&format!("uart {} {byte}", time / CYCLE_PS))?;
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
}
