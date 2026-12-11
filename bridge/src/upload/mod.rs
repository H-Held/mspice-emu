// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! Firmware upload over the ESP ROM serial bootloader (emu#023), as the
//! host behind a USB-UART bridge does it with esptool: classic DTR/RTS
//! reset into download mode, SYNC, optional baud change, compressed flash
//! write, MD5 check, hard reset by RTS. Pure state machine in virtual time
//! (ps): the `esp32s3` adapter feeds it the UART0 bytes of the chip and the
//! EN level and asks it what to send when.
//!
//! Pins of the bridge: `DTR` and `RTS`, level high = not asserted. The
//! usual auto-reset circuit pulls EN low for RTS asserted with DTR not
//! asserted, GPIO0 low for DTR asserted with RTS not asserted.

pub(crate) mod md5;
pub mod port;
mod rom;

use std::collections::VecDeque;

use crate::{Error, Level};
use rom::{Op, Reply, SlipDecoder};

const MS: u64 = 1_000_000_000;
/// Baud rate of the ROM bootloader after reset.
pub const ROM_BAUD: u64 = 115_200;
/// Between two control line writes of the host (each one USB control
/// transfer on the bridge, about one 1 ms USB frame).
const CONTROL_GAP: u64 = MS;
/// esptool `classic_bootloader_reset`: EN held low, then GPIO0 held low
/// after the EN release.
const ENTER_BOOT_DELAY: u64 = 100 * MS;
const RESET_DELAY: u64 = 50 * MS;
/// esptool `hard_reset`: EN low for 100 ms.
const HARD_RESET_HOLD: u64 = 100 * MS;
/// Host reaction after a complete reply (USB latency of the bridge).
const TURNAROUND: u64 = MS;
/// esptool `SYNC_TIMEOUT`, per SYNC attempt.
const SYNC_TIMEOUT: u64 = 100 * MS;
/// No SYNC reply within this time after the reset: `EMU051`.
pub const SYNC_WINDOW_MS: u64 = 1000;
/// esptool `DEFAULT_TIMEOUT`.
const DEFAULT_TIMEOUT: u64 = 3000 * MS;
/// esptool `ERASE_REGION_TIMEOUT_PER_MB` and `MD5_TIMEOUT_PER_MB`.
const ERASE_PER_MB: u64 = 40_000 * MS;
const MD5_PER_MB: u64 = 8_000 * MS;
/// esptool waits this long after `CHANGE_BAUDRATE`, then drops the input.
const BAUD_SETTLE: u64 = 50 * MS;
/// ROM loader block size (esptool `FLASH_WRITE_SIZE` without stub).
const BLOCK: usize = 0x400;

/// What the host does at a time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HostOut {
    /// Control line `DTR` or `RTS` changes.
    Pin {
        time: u64,
        pin: &'static str,
        level: Level,
    },
    /// Bytes on the bridge TXD (chip RXD), back to back from `time`.
    Tx { time: u64, baud: u64, data: Vec<u8> },
}

/// Progress line for the user (`upload` prints them).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    pub time: u64,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Running,
    Done,
    Failed(Error),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Reset,
    Sync,
    Baud,
    Attach,
    Params,
    Begin,
    Data(u32),
    Md5,
    HardReset,
}

impl Stage {
    const fn name(self) -> &'static str {
        match self {
            Self::Reset => "reset into download mode",
            Self::Sync => "sync",
            Self::Baud => "change baud rate",
            Self::Attach => "attach flash",
            Self::Params => "set flash parameters",
            Self::Begin => "erase flash",
            Self::Data(_) => "write flash",
            Self::Md5 => "verify",
            Self::HardReset => "hard reset",
        }
    }
}

#[derive(Clone, Debug)]
enum Action {
    Pin(&'static str, Level),
    /// Start a stage (send its command).
    Enter(Stage),
    /// A reply frame is handled (complete + turnaround).
    Reply(Vec<u8>),
    /// The reply to command number `.0` is late.
    Timeout(u64),
    Finish,
}

#[derive(Clone, Debug)]
struct Await {
    op: Op,
    id: u64,
    stage: Stage,
    timeout_ms: u64,
}

/// One upload, from the reset into download mode to the hard reset.
#[derive(Clone, Debug)]
pub struct Host {
    image_len: usize,
    compressed: Vec<u8>,
    md5: String,
    flash_size: u64,
    baud: u64,
    tx_baud: u64,
    dtr: Level,
    rts: Level,
    /// Planned actions, sorted by time (equal times in order of planning).
    plan: VecDeque<(u64, Action)>,
    awaiting: Option<Await>,
    next_id: u64,
    sync_start: u64,
    /// Bytes after a baud change are dropped until this time.
    ignore_until: u64,
    decoder: SlipDecoder,
    /// Chip output outside SLIP frames since the reset (ROM banner).
    text: Vec<u8>,
    en_fell: bool,
    en_rose: bool,
    reports: Vec<Report>,
    outcome: Outcome,
    step: Stage,
}

impl Host {
    /// Upload of `image` to flash offset 0 of a chip with `flash_size`
    /// bytes, at `baud` after the sync (115200: no baud change).
    pub fn new(image: &[u8], flash_size: u64, baud: u64) -> Result<Self, Error> {
        if image.len() as u64 > flash_size {
            return Err(Error::ImageTooLarge {
                size: image.len() as u64,
                flash: flash_size,
            });
        }
        let compressed = miniz_oxide::deflate::compress_to_vec_zlib(image, 9);
        Ok(Self {
            image_len: image.len(),
            compressed,
            md5: md5::hex(&md5::digest(image)),
            flash_size,
            baud,
            tx_baud: ROM_BAUD,
            dtr: Level::High,
            rts: Level::High,
            plan: VecDeque::new(),
            awaiting: None,
            next_id: 0,
            sync_start: 0,
            ignore_until: 0,
            decoder: SlipDecoder::default(),
            text: Vec::new(),
            en_fell: false,
            en_rose: false,
            reports: Vec::new(),
            outcome: Outcome::Running,
            step: Stage::Reset,
        })
    }

    /// Starts at `t0` with esptool's classic reset into download mode.
    pub fn start(&mut self, t0: u64) {
        self.report(t0, Stage::Reset.name().to_string());
        // set_dtr(high) is no change at t0; then one write per gap.
        let rts_low = t0 + CONTROL_GAP;
        let dtr_low = rts_low + ENTER_BOOT_DELAY;
        let rts_high = dtr_low + CONTROL_GAP;
        let dtr_high = rts_high + RESET_DELAY;
        self.schedule(t0, Action::Pin("DTR", Level::High));
        self.schedule(rts_low, Action::Pin("RTS", Level::Low));
        self.schedule(dtr_low, Action::Pin("DTR", Level::Low));
        self.schedule(rts_high, Action::Pin("RTS", Level::High));
        self.schedule(dtr_high, Action::Pin("DTR", Level::High));
        self.schedule(dtr_high + CONTROL_GAP, Action::Enter(Stage::Sync));
    }

    pub const fn outcome(&self) -> &Outcome {
        &self.outcome
    }

    /// Name of the step in progress (for an upload cut short).
    pub const fn step(&self) -> &'static str {
        self.step.name()
    }

    /// Ends a running upload with `error` (the simulation ended).
    pub fn abort(&mut self, error: Error) {
        if self.outcome == Outcome::Running {
            self.fail(error);
        }
    }

    /// Progress lines since the last call.
    pub fn take_reports(&mut self) -> Vec<Report> {
        std::mem::take(&mut self.reports)
    }

    /// Time of the next action, `None` when nothing is planned.
    pub fn next_time(&self) -> Option<u64> {
        self.plan.front().map(|(time, _)| *time)
    }

    /// Level of `DTR` or `RTS`.
    pub fn level(&self, pin: &str) -> Level {
        if pin == "DTR" { self.dtr } else { self.rts }
    }

    /// EN of the chip changed (input from the engine).
    pub const fn en(&mut self, level: Level) {
        match level {
            Level::Low => self.en_fell = true,
            Level::High if self.en_fell => self.en_rose = true,
            Level::High => {}
        }
    }

    /// One byte of the chip's UART0, its stop bit ends at `end`.
    pub fn receive(&mut self, end: u64, byte: u8) {
        if self.outcome != Outcome::Running || end < self.ignore_until {
            return;
        }
        match self.decoder.push(byte) {
            rom::Decoded::Text(byte) => self.text.push(byte),
            rom::Decoded::Frame(frame) => self.schedule(end + TURNAROUND, Action::Reply(frame)),
            rom::Decoded::None => {}
        }
    }

    /// Runs every action planned up to `now`; returns the outputs.
    pub fn run_until(&mut self, now: u64) -> Vec<HostOut> {
        let mut out = Vec::new();
        while let Some((time, _)) = self.plan.front() {
            if *time > now || self.outcome != Outcome::Running {
                break;
            }
            let Some((time, action)) = self.plan.pop_front() else {
                break;
            };
            self.act(time, action, &mut out);
        }
        out
    }

    fn schedule(&mut self, time: u64, action: Action) {
        let at = self.plan.partition_point(|(planned, _)| *planned <= time);
        self.plan.insert(at, (time, action));
    }

    fn report(&mut self, time: u64, text: String) {
        self.reports.push(Report { time, text });
    }

    fn fail(&mut self, error: Error) {
        self.plan.clear();
        self.awaiting = None;
        self.outcome = Outcome::Failed(error);
    }

    fn act(&mut self, time: u64, action: Action, out: &mut Vec<HostOut>) {
        match action {
            Action::Pin(pin, level) => {
                let current = if pin == "DTR" {
                    &mut self.dtr
                } else {
                    &mut self.rts
                };
                if *current != level {
                    *current = level;
                    out.push(HostOut::Pin { time, pin, level });
                }
            }
            Action::Enter(stage) => self.enter(time, stage, out),
            Action::Reply(frame) => self.reply(time, &frame, out),
            Action::Timeout(id) => self.timeout(time, id, out),
            Action::Finish => {
                self.report(time, "done".to_string());
                self.outcome = Outcome::Done;
            }
        }
    }

    /// Sends command `op` with `data` for `stage`; the reply is due within
    /// `timeout` after the last byte.
    fn send(
        &mut self,
        time: u64,
        stage: Stage,
        op: Op,
        data: &[u8],
        timeout: u64,
        out: &mut Vec<HostOut>,
    ) {
        let bytes = rom::command(op, data);
        self.send_raw(time, stage, op, bytes, timeout, out);
    }

    fn enter(&mut self, time: u64, stage: Stage, out: &mut Vec<HostOut>) {
        self.step = stage;
        match stage {
            Stage::Reset | Stage::HardReset => {}
            Stage::Sync => {
                if self.sync_start == 0 {
                    self.sync_start = time;
                    self.report(time, Stage::Sync.name().to_string());
                }
                self.send(time, stage, Op::Sync, &rom::SYNC_DATA, SYNC_TIMEOUT, out);
            }
            Stage::Baud => {
                self.report(time, format!("change baud rate to {}", self.baud));
                let data = rom::words(&[self.baud as u32, 0]);
                self.send(time, stage, Op::ChangeBaudrate, &data, DEFAULT_TIMEOUT, out);
            }
            Stage::Attach => {
                self.report(time, Stage::Attach.name().to_string());
                self.send(time, stage, Op::SpiAttach, &[0; 8], DEFAULT_TIMEOUT, out);
            }
            Stage::Params => {
                // esptool flash_set_parameters: id, size, block, sector,
                // page, status mask.
                let data =
                    rom::words(&[0, self.flash_size as u32, 64 * 1024, 4 * 1024, 256, 0xFFFF]);
                self.send(time, stage, Op::SpiSetParams, &data, DEFAULT_TIMEOUT, out);
            }
            Stage::Begin => {
                let erase_blocks = self.image_len.div_ceil(BLOCK);
                let write_size = (erase_blocks * BLOCK) as u64;
                let blocks = self.compressed.len().div_ceil(BLOCK);
                self.report(
                    time,
                    format!(
                        "erase and write {} bytes ({} compressed)",
                        self.image_len,
                        self.compressed.len()
                    ),
                );
                // Size, blocks, block size, offset, not encrypted.
                let data = rom::words(&[write_size as u32, blocks as u32, BLOCK as u32, 0, 0]);
                let timeout = per_mb(ERASE_PER_MB, write_size);
                self.send(time, stage, Op::FlashDeflBegin, &data, timeout, out);
            }
            Stage::Data(seq) => {
                let start = seq as usize * BLOCK;
                let end = (start + BLOCK).min(self.compressed.len());
                let block = &self.compressed[start..end];
                let mut data = rom::words(&[block.len() as u32, seq, 0, 0]);
                data.extend_from_slice(block);
                let checksum = rom::checksum(block);
                let bytes = rom::command_with_checksum(Op::FlashDeflData, &data, checksum);
                self.send_raw(time, stage, Op::FlashDeflData, bytes, DEFAULT_TIMEOUT, out);
            }
            Stage::Md5 => {
                self.report(time, Stage::Md5.name().to_string());
                let data = rom::words(&[0, self.image_len as u32, 0, 0]);
                let timeout = per_mb(MD5_PER_MB, self.image_len as u64);
                self.send(time, stage, Op::SpiFlashMd5, &data, timeout, out);
            }
        }
    }

    /// Like [`Host::send`] with a frame built by the caller.
    fn send_raw(
        &mut self,
        time: u64,
        stage: Stage,
        op: Op,
        bytes: Vec<u8>,
        timeout: u64,
        out: &mut Vec<HostOut>,
    ) {
        let end = time + bytes.len() as u64 * frame_ps(self.tx_baud);
        let id = self.next_id;
        self.next_id += 1;
        self.awaiting = Some(Await {
            op,
            id,
            stage,
            timeout_ms: timeout / MS,
        });
        self.schedule(end + timeout, Action::Timeout(id));
        out.push(HostOut::Tx {
            time,
            baud: self.tx_baud,
            data: bytes,
        });
    }

    fn reply(&mut self, time: u64, frame: &[u8], out: &mut Vec<HostOut>) {
        let Some(awaiting) = self.awaiting.clone() else {
            return;
        };
        let Some(reply) = Reply::parse(frame) else {
            return;
        };
        // Other replies (more SYNC answers of the ROM) are skipped, as
        // esptool does.
        if reply.op != awaiting.op as u8 {
            return;
        }
        let stage = awaiting.stage;
        let wanted = if awaiting.op == Op::SpiFlashMd5 {
            32
        } else {
            0
        };
        if let Some((status, reason)) = reply.failure(wanted) {
            self.fail(Error::Rom {
                step: stage.name(),
                text: format!(
                    "{} failed with status 0x{status:02x} 0x{reason:02x}",
                    awaiting.op.name()
                ),
            });
            return;
        }
        self.awaiting = None;
        // Drop the pending timeout of this command.
        self.plan
            .retain(|(_, action)| !matches!(action, Action::Timeout(id) if *id == awaiting.id));
        let next = match stage {
            Stage::Sync if self.baud == ROM_BAUD => Stage::Attach,
            Stage::Sync => Stage::Baud,
            Stage::Baud => {
                self.tx_baud = self.baud;
                self.ignore_until = time + BAUD_SETTLE;
                self.decoder = SlipDecoder::default();
                self.schedule(time + BAUD_SETTLE, Action::Enter(Stage::Attach));
                return;
            }
            Stage::Attach => Stage::Params,
            Stage::Params => Stage::Begin,
            Stage::Begin => Stage::Data(0),
            Stage::Data(seq) => {
                let blocks = self.compressed.len().div_ceil(BLOCK) as u32;
                if seq + 1 < blocks {
                    Stage::Data(seq + 1)
                } else {
                    Stage::Md5
                }
            }
            Stage::Md5 => {
                let flash = String::from_utf8_lossy(&reply.data[..32]).to_lowercase();
                if flash != self.md5 {
                    self.fail(Error::Rom {
                        step: stage.name(),
                        text: format!("MD5 mismatch: flash {flash}, image {}", self.md5),
                    });
                    return;
                }
                self.hard_reset(time);
                return;
            }
            Stage::Reset | Stage::HardReset => return,
        };
        self.enter(time, next, out);
    }

    fn hard_reset(&mut self, time: u64) {
        self.step = Stage::HardReset;
        self.report(time, Stage::HardReset.name().to_string());
        self.schedule(time, Action::Pin("DTR", Level::High));
        self.schedule(time + CONTROL_GAP, Action::Pin("RTS", Level::Low));
        let release = time + CONTROL_GAP + HARD_RESET_HOLD;
        self.schedule(release, Action::Pin("RTS", Level::High));
        self.schedule(release, Action::Finish);
    }

    fn timeout(&mut self, time: u64, id: u64, out: &mut Vec<HostOut>) {
        let Some(awaiting) = self.awaiting.clone() else {
            return;
        };
        if awaiting.id != id {
            return;
        }
        if awaiting.stage == Stage::Sync {
            if time - self.sync_start < SYNC_WINDOW_MS * MS {
                self.enter(time, Stage::Sync, out);
                return;
            }
            let diagnosis = self.diagnosis();
            self.report(
                time,
                format!("failed step '{}': {diagnosis}", Stage::Reset.name()),
            );
            self.fail(Error::UploadSync { ms: SYNC_WINDOW_MS });
            return;
        }
        self.fail(Error::Rom {
            step: awaiting.stage.name(),
            text: format!(
                "no reply to {} within {} ms",
                awaiting.op.name(),
                awaiting.timeout_ms
            ),
        });
    }

    /// Why the chip did not answer SYNC, from EN and the ROM banner.
    fn diagnosis(&self) -> String {
        if !self.en_fell {
            return "EN did not go low when RTS was asserted".to_string();
        }
        if !self.en_rose {
            return "EN did not rise after the reset".to_string();
        }
        let text = String::from_utf8_lossy(&self.text);
        let boot = text
            .rfind("boot:0x")
            .and_then(|at| text[at..].lines().next())
            .map(str::trim_end);
        match boot {
            Some(boot) if boot.contains("DOWNLOAD") => {
                format!("ROM in download mode ({boot}) but no reply to SYNC")
            }
            Some(boot) => format!(
                "ROM reports {boot}, not download mode; GPIO0 must be low at the rising edge of EN"
            ),
            None => "no ROM output after EN rose".to_string(),
        }
    }
}

/// One 8N1 frame (10 bits) at `baud`, in ps.
pub(crate) const fn frame_ps(baud: u64) -> u64 {
    10 * 1_000_000_000_000 / baud
}

/// esptool `timeout_per_mb`: at least the default timeout.
fn per_mb(per_mb: u64, size: u64) -> u64 {
    (per_mb * size / 1_000_000).max(DEFAULT_TIMEOUT)
}

#[cfg(test)]
mod tests;
