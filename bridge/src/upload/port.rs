// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! Virtual USB-UART bridge of an ESP32-S3 board (emu#023 R2, R3): output
//! pins `DTR` and `RTS` for the engine's auto-reset circuit, TXD/RXD
//! wired to UART0 (GPIO44/GPIO43) inside the endpoint, and a TCP port
//! where `mspice-emu upload` hands in an image.
//!
//! Port protocol (one upload per connection, lines end with `\n`):
//! client sends `mspice-emu-upload 1 <baud> <size>` and `<size>` image
//! bytes; the endpoint answers `step <ps> <text>` lines, then `done <ps>`
//! or `error <code> <text>`.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::time::Duration;

use super::{Host, HostOut, Outcome};
use crate::{Adapter, Error, Level, PinCaps, PinEvent, SimTime, Stop, UartEvent};

/// UART0 of the ESP32-S3 (ESP-IDF default pins).
const CHIP_TX: &str = "GPIO43";
const CHIP_RX: &str = "GPIO44";
pub const HEADER: &str = "mspice-emu-upload 1";
/// Time to read the request after the connection (the client sends it at
/// once; the run does not wait longer for a stuck client).
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);

struct Job {
    host: Host,
    stream: TcpStream,
}

/// Wraps the `esp32s3` adapter.
pub struct UsbUart {
    inner: Box<dyn Adapter>,
    pins: Vec<String>,
    listener: Arc<TcpListener>,
    flash_size: u64,
    job: Option<Job>,
    dtr: Level,
    rts: Level,
    /// Own output events not yet returned by `advance`.
    queue: VecDeque<Stop>,
    /// Bytes given to UART0 RX that lie in the future of the chip:
    /// `discard_inputs_after` drops them in the emulator, so they are sent
    /// again (time ps, byte).
    sent: Vec<(u64, u8)>,
    /// EN inputs from the engine not yet reached (for the diagnosis).
    en: Vec<(u64, Level)>,
}

impl std::fmt::Debug for UsbUart {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UsbUart")
            .field("flash_size", &self.flash_size)
            .field("upload", &self.job.is_some())
            .finish_non_exhaustive()
    }
}

impl UsbUart {
    /// `listener` must be non-blocking.
    pub fn new(inner: Box<dyn Adapter>, listener: Arc<TcpListener>, flash_size: u64) -> Self {
        let mut pins = inner.pins().to_vec();
        pins.extend(["DTR".to_string(), "RTS".to_string()]);
        Self {
            inner,
            pins,
            listener,
            flash_size,
            job: None,
            dtr: Level::High,
            rts: Level::High,
            queue: VecDeque::new(),
            sent: Vec::new(),
            en: Vec::new(),
        }
    }

    /// Takes a waiting upload request; it starts now.
    fn poll(&mut self) {
        if self.job.is_some() {
            return;
        }
        let Ok((stream, _)) = self.listener.accept() else {
            return;
        };
        let mut stream = stream;
        match self.request(&stream) {
            Ok(mut host) => {
                host.start(self.inner.now().as_ps());
                self.job = Some(Job { host, stream });
            }
            Err(error) => {
                let _ = writeln!(stream, "error {} {error}", error.code());
                // Read the rest (to the client's end of request or the
                // timeout): closing with unread data would reset the
                // connection and lose the error line.
                let _ = stream.shutdown(std::net::Shutdown::Write);
                let _ = std::io::copy(&mut stream, &mut std::io::sink());
            }
        }
    }

    fn request(&self, stream: &TcpStream) -> Result<Host, Error> {
        let bad = |text: &str| Error::UploadPort {
            text: text.to_string(),
        };
        stream
            .set_nonblocking(false)
            .and_then(|()| stream.set_read_timeout(Some(REQUEST_TIMEOUT)))
            .map_err(|error| bad(&error.to_string()))?;
        let mut reader = BufReader::new(stream);
        let mut line = String::new();
        reader
            .read_line(&mut line)
            .map_err(|_| bad("no upload request"))?;
        let fields: Vec<&str> = line.trim_end().split(' ').collect();
        let (baud, size) = match fields.as_slice() {
            [magic, version, baud, size] if format!("{magic} {version}") == HEADER => {
                (baud.parse::<u64>().ok(), size.parse::<u64>().ok())
            }
            _ => (None, None),
        };
        let (Some(baud), Some(size)) = (baud, size) else {
            return Err(bad(&format!(
                "invalid upload request '{}'",
                line.trim_end().chars().take(80).collect::<String>()
            )));
        };
        if !(1200..=5_000_000).contains(&baud) {
            return Err(bad(&format!("invalid baud rate {baud}")));
        }
        if size > self.flash_size {
            return Err(Error::ImageTooLarge {
                size,
                flash: self.flash_size,
            });
        }
        let mut image = Vec::new();
        reader
            .take(size)
            .read_to_end(&mut image)
            .map_err(|_| bad("image incomplete"))?;
        if image.len() as u64 != size {
            return Err(bad("image incomplete"));
        }
        Host::new(&image, self.flash_size, baud)
    }

    /// Runs the upload host up to the current time.
    fn step(&mut self) -> Result<(), Error> {
        let now = self.inner.now().as_ps();
        let Some(job) = &mut self.job else {
            return Ok(());
        };
        for (time, level) in &self.en {
            if *time <= now {
                job.host.en(*level);
            }
        }
        self.en.retain(|(time, _)| *time > now);
        for out in job.host.run_until(now) {
            match out {
                HostOut::Pin { time, pin, level } => {
                    if pin == "DTR" {
                        self.dtr = level;
                    } else {
                        self.rts = level;
                    }
                    self.queue.push_back(Stop::Event(PinEvent {
                        time: SimTime::from_ps(time),
                        pin: pin.to_string(),
                        level,
                    }));
                }
                HostOut::Tx { time, baud, data } => {
                    let frame = super::frame_ps(baud);
                    self.sent.extend(
                        data.iter()
                            .enumerate()
                            .map(|(i, byte)| (time + i as u64 * frame, *byte)),
                    );
                    self.inner.input_uart(&UartEvent {
                        time: SimTime::from_ps(time),
                        pin: CHIP_RX.to_string(),
                        baud,
                        format: "8N1".to_string(),
                        data,
                    })?;
                }
            }
        }
        self.report();
        Ok(())
    }

    /// Sends progress to the client; ends the job when it is over.
    fn report(&mut self) {
        let Some(job) = &mut self.job else {
            return;
        };
        let mut lines = String::new();
        for report in job.host.take_reports() {
            if report.text == "done" {
                continue;
            }
            lines.push_str(&format!("step {} {}\n", report.time, report.text));
        }
        let end = match job.host.outcome() {
            Outcome::Running => None,
            Outcome::Done => Some(format!("done {}\n", self.inner.now().as_ps())),
            Outcome::Failed(error) => Some(format!("error {} {error}\n", error.code())),
        };
        lines.push_str(end.as_deref().unwrap_or(""));
        // A client that went away does not stop the simulation.
        let gone = job.stream.write_all(lines.as_bytes()).is_err();
        if gone || end.is_some() {
            self.job = None;
        }
    }
}

impl Drop for UsbUart {
    fn drop(&mut self) {
        if let Some(job) = &mut self.job {
            let step = job.host.step();
            job.host.abort(Error::Rom {
                step,
                text: "the simulation ended".to_string(),
            });
            self.report();
        }
    }
}

impl Adapter for UsbUart {
    fn pins(&self) -> &[String] {
        &self.pins
    }

    fn now(&self) -> SimTime {
        self.inner.now()
    }

    fn level(&self, pin: &str) -> Result<Level, Error> {
        match pin {
            "DTR" => Ok(self.dtr),
            "RTS" => Ok(self.rts),
            _ => self.inner.level(pin),
        }
    }

    fn advance(&mut self, until: SimTime) -> Result<Stop, Error> {
        loop {
            if let Some(stop) = self.queue.pop_front() {
                return Ok(stop);
            }
            self.poll();
            self.step()?;
            if let Some(stop) = self.queue.pop_front() {
                return Ok(stop);
            }
            let now = self.inner.now();
            let next = self
                .job
                .as_ref()
                .and_then(|job| job.host.next_time())
                .map(SimTime::from_ps);
            let target = match next {
                Some(next) if next < until => next,
                _ => until,
            };
            if target <= now && target < until {
                continue;
            }
            let stop = self.inner.advance(target)?;
            let now = self.inner.now().as_ps();
            self.sent.retain(|(time, _)| *time > now);
            if let (Stop::Uart(uart), Some(job)) = (&stop, &mut self.job)
                && uart.pin == CHIP_TX
            {
                let frame = super::frame_ps(uart.baud);
                for (i, byte) in uart.data.iter().enumerate() {
                    job.host
                        .receive(uart.time.as_ps() + (i as u64 + 1) * frame, *byte);
                }
            }
            match stop {
                Stop::Reached(time) if time < until => {}
                other => return Ok(other),
            }
        }
    }

    fn resolution_ps(&self) -> u64 {
        self.inner.resolution_ps()
    }

    fn caps(&self, pin: &str) -> PinCaps {
        match pin {
            "DTR" | "RTS" => PinCaps {
                output: true,
                ..PinCaps::default()
            },
            _ => self.inner.caps(pin),
        }
    }

    fn capabilities(&self) -> Vec<String> {
        self.inner.capabilities()
    }

    fn map_adc(&mut self, pins: &[String]) -> Result<(), Error> {
        self.inner.map_adc(pins)
    }

    fn value(&mut self, volts: f64) -> Result<(), Error> {
        self.inner.value(volts)
    }

    fn input_edge(&mut self, time: SimTime, pin: &str, level: Level) -> Result<(), Error> {
        if pin == "EN" {
            self.en.push((time.as_ps(), level));
        }
        self.inner.input_edge(time, pin, level)
    }

    fn uart_receiver(&self, pin: &str) -> bool {
        self.inner.uart_receiver(pin)
    }

    fn input_uart(&mut self, uart: &UartEvent) -> Result<(), Error> {
        self.inner.input_uart(uart)
    }

    fn discard_inputs_after(&mut self, time: SimTime) -> Result<(), Error> {
        self.inner.discard_inputs_after(time)?;
        self.en.retain(|(at, _)| *at <= time.as_ps());
        let resend: Vec<(u64, u8)> = self
            .sent
            .iter()
            .copied()
            .filter(|(at, _)| *at > time.as_ps())
            .collect();
        for (at, byte) in resend {
            self.inner.input_uart(&UartEvent {
                time: SimTime::from_ps(at),
                pin: CHIP_RX.to_string(),
                baud: 115_200,
                format: "8N1".to_string(),
                data: vec![byte],
            })?;
        }
        Ok(())
    }

    fn stopper(&self) -> Option<crate::Stopper> {
        self.inner.stopper()
    }

    fn run_report(&self) -> Option<crate::mem::RunReport> {
        self.inner.run_report()
    }
}
