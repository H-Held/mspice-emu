// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

use crate::{
    Error, Level, PinCaps, PinEvent, PowerEvent, PwmEvent, SampleRequest, SimTime, UartEvent,
};

/// Ends a running emulator from another thread (see [`Adapter::stopper`]).
pub type Stopper = Box<dyn Fn() + Send + Sync>;

/// Why [`Adapter::advance`] stopped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stop {
    /// The requested time was reached. No event is left up to this time.
    Reached(SimTime),
    /// An event came first. The current time is the event time.
    Event(PinEvent),
    /// A UART byte came first (output event like [`Stop::Event`]).
    Uart(UartEvent),
    /// A PWM started or changed (output event like [`Stop::Event`]).
    Pwm(PwmEvent),
    /// The firmware changed a power state (output event like
    /// [`Stop::Event`], sent only when the engine agreed `power`).
    Power(PowerEvent),
    /// The firmware samples an analog input. Not an output event: the
    /// adapter waits for [`Adapter::value`], then `advance` goes on.
    Sample(SampleRequest),
}

/// Common interface of all emulators. `Send`: a session runs in its own thread.
///
/// An error leaves the state unchanged.
pub trait Adapter: Send {
    /// Names of all pins.
    fn pins(&self) -> &[String];

    /// Current time.
    fn now(&self) -> SimTime;

    /// Current level of a pin.
    fn level(&self, pin: &str) -> Result<Level, Error>;

    /// Runs until `until` or until the first event, whichever comes first.
    ///
    /// An event exactly at `until` is reported before [`Stop::Reached`].
    fn advance(&mut self, until: SimTime) -> Result<Stop, Error>;

    /// Native time step in ps (`resolution_ps`). Event times are multiples.
    fn resolution_ps(&self) -> u64 {
        1
    }

    /// Modes a pin offers. Default: output only.
    fn caps(&self, pin: &str) -> PinCaps {
        let _ = pin;
        PinCaps {
            output: true,
            ..PinCaps::default()
        }
    }

    /// Reason why `pin` cannot be mapped as `out` (`P0010` in `pinmap`),
    /// for pins the target lists without an output driver. Default: none.
    fn output_refused(&self, pin: &str) -> Option<String> {
        let _ = pin;
        None
    }

    /// Protocol capabilities this adapter supports (`sample`, `uart`, ...).
    fn capabilities(&self) -> Vec<String> {
        Vec::new()
    }

    /// The pins mapped as `adc` by the engine (after `pinmap`).
    fn map_adc(&mut self, pins: &[String]) -> Result<(), Error> {
        let _ = pins;
        Ok(())
    }

    /// Answer to the open [`Stop::Sample`]: node voltage in V.
    fn value(&mut self, volts: f64) -> Result<(), Error> {
        let _ = volts;
        Err(Error::Emulator {
            text: "no sample is open".to_string(),
        })
    }

    /// Input level on an input pin from `time` on (pending until applied).
    /// Default: ignored (adapter without input pins).
    fn input_edge(&mut self, time: SimTime, pin: &str, level: Level) -> Result<(), Error> {
        let _ = (time, pin, level);
        Ok(())
    }

    /// `false`: `uart` input on this `in` pin is refused (`P0010`).
    fn uart_receiver(&self, pin: &str) -> bool {
        let _ = pin;
        true
    }

    /// Bytes for an input pin with a UART (pending until applied).
    /// Default: ignored.
    fn input_uart(&mut self, uart: &UartEvent) -> Result<(), Error> {
        let _ = uart;
        Ok(())
    }

    /// Drops pending inputs after `time` (speculative inputs after an early
    /// stop, DRAFT.md section 7).
    fn discard_inputs_after(&mut self, time: SimTime) -> Result<(), Error> {
        let _ = time;
        Ok(())
    }

    /// The engine agreed `power` (emu#028): report power changes. Adapters
    /// whose emulator reports them always need nothing. Default: nothing.
    fn enable_power(&mut self) -> Result<(), Error> {
        Ok(())
    }

    /// Ends a running [`Adapter::advance`] from another thread: it then
    /// returns an error soon. For adapters whose `advance` can run long
    /// (emulator processes). Default: none, `advance` always ends soon.
    fn stopper(&self) -> Option<Stopper> {
        None
    }

    /// Runtime memory report so far (emu#022 R4). Default: none (targets
    /// without one).
    fn run_report(&self) -> Option<crate::mem::RunReport> {
        None
    }
}
