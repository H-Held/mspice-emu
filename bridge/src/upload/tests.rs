// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! [`Host`] against a fake ESP32-S3: two-transistor auto-reset circuit, EN
//! with or without RC delay, ROM bootloader replies as traced from the
//! real ROM (status 2 bytes + 2 reserved).

use std::collections::VecDeque;

use super::rom::{Decoded, SlipDecoder, slip};
use super::*;

const US: u64 = 1_000_000;
/// EN crossing V_IH with 10 kOhm / 1 uF (0.75 VDD: 1.386 tau).
const EN_RC_DELAY: u64 = 13_863 * US;
const FLASH: u64 = 8 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Boot {
    Download,
    Flash,
}

#[derive(Default)]
struct Faults {
    /// `(op, status, reason)`: this command fails.
    fail: Option<(u8, u8, u8)>,
    /// No reply to this command.
    silent: Option<u8>,
    /// The flash keeps a wrong byte.
    corrupt: bool,
}

struct Chip {
    /// `None`: EN and GPIO0 not connected to the bridge.
    en_delay: Option<u64>,
    dtr: Level,
    rts: Level,
    en: bool,
    en_rise: Option<u64>,
    boot: Option<Boot>,
    boots: Vec<(u64, Boot)>,
    baud: u64,
    decoder: SlipDecoder,
    /// UART0 bytes of the chip: end of stop bit, byte.
    out: VecDeque<(u64, u8)>,
    compressed: Vec<u8>,
    flash: Vec<u8>,
    faults: Faults,
}

impl Chip {
    fn new(en_delay: Option<u64>, faults: Faults) -> Self {
        Self {
            en_delay,
            dtr: Level::High,
            rts: Level::High,
            en: true,
            en_rise: None,
            boot: Some(Boot::Flash),
            boots: Vec::new(),
            baud: ROM_BAUD,
            decoder: SlipDecoder::default(),
            out: VecDeque::new(),
            compressed: Vec::new(),
            flash: vec![0xFF; 64 * 1024],
            faults,
        }
    }

    fn next_time(&self) -> Option<u64> {
        [self.en_rise, self.out.front().map(|(time, _)| *time)]
            .into_iter()
            .flatten()
            .min()
    }

    fn send(&mut self, time: u64, bytes: &[u8]) {
        let frame = 10 * 1_000_000_000_000 / self.baud;
        let start = self.out.back().map_or(time, |(end, _)| (*end).max(time));
        for (i, byte) in bytes.iter().enumerate() {
            self.out.push_back((start + (i as u64 + 1) * frame, *byte));
        }
    }

    fn pin(&mut self, time: u64, pin: &str, level: Level, host: &mut Host) {
        if pin == "DTR" {
            self.dtr = level;
        } else {
            self.rts = level;
        }
        let Some(delay) = self.en_delay else {
            return;
        };
        // Q1 pulls EN low: RTS asserted, DTR not.
        let pulled = self.dtr == Level::High && self.rts == Level::Low;
        if pulled {
            self.en_rise = None;
            if self.en {
                self.en = false;
                self.boot = None;
                self.out.clear();
                host.en(Level::Low);
            }
        } else if !self.en && self.en_rise.is_none() {
            self.en_rise = Some(time + delay);
        }
    }

    fn rise(&mut self, time: u64, host: &mut Host) {
        self.en_rise = None;
        self.en = true;
        host.en(Level::High);
        // Q2 pulls GPIO0 low: DTR asserted, RTS not.
        let gpio0_low = self.dtr == Level::Low && self.rts == Level::High;
        let boot = if gpio0_low {
            Boot::Download
        } else {
            Boot::Flash
        };
        self.boot = Some(boot);
        self.boots.push((time, boot));
        self.baud = ROM_BAUD;
        self.decoder = SlipDecoder::default();
        let banner: &[u8] = if gpio0_low {
            b"ESP-ROM:esp32s3-20210327\r\nrst:0x1 (POWERON),boot:0x0 (DOWNLOAD(USB/UART0))\r\nwaiting for download\r\n"
        } else {
            b"ESP-ROM:esp32s3-20210327\r\nrst:0x1 (POWERON),boot:0x8 (SPI_FAST_FLASH_BOOT)\r\nhello\r\n"
        };
        self.send(time + 2 * MS, banner);
    }

    fn receive(&mut self, time: u64, baud: u64, data: &[u8]) {
        if self.boot != Some(Boot::Download) || baud != self.baud {
            return;
        }
        let frame = 10 * 1_000_000_000_000 / baud;
        for (i, byte) in data.iter().enumerate() {
            if let Decoded::Frame(packet) = self.decoder.push(*byte) {
                self.command(time + (i as u64 + 1) * frame + 100 * US, &packet);
            }
        }
    }

    fn reply(&mut self, time: u64, op: u8, value: u32, data: &[u8]) {
        let mut packet = vec![0x01, op];
        packet.extend_from_slice(&(data.len() as u16).to_le_bytes());
        packet.extend_from_slice(&value.to_le_bytes());
        packet.extend_from_slice(data);
        self.send(time, &slip(&packet));
    }

    fn command(&mut self, time: u64, packet: &[u8]) {
        let op = packet[1];
        let data = &packet[8..];
        if self.faults.silent == Some(op) {
            return;
        }
        if let Some((fail_op, status, reason)) = self.faults.fail
            && fail_op == op
        {
            self.reply(time, op, 0, &[status, reason, 0, 0]);
            return;
        }
        let ok = [0, 0, 0, 0];
        match op {
            0x08 => {
                // The ROM answers SYNC several times.
                for _ in 0..4 {
                    self.reply(time, op, 0x2012_0707, &ok);
                }
            }
            0x0F => {
                self.reply(time, op, 0, &ok);
                // The reply still goes out at the old rate (queued above).
                self.baud = u64::from(u32::from_le_bytes(data[..4].try_into().unwrap()));
            }
            0x10 => {
                self.compressed.clear();
                // 1 ms per 4 KiB sector.
                let size = u32::from_le_bytes(data[..4].try_into().unwrap());
                self.reply(time + u64::from(size) / 4096 * MS, op, 0, &ok);
            }
            0x11 => {
                let size = u32::from_le_bytes(data[..4].try_into().unwrap()) as usize;
                let block = &data[16..16 + size];
                let checksum = u32::from_le_bytes(packet[4..8].try_into().unwrap());
                assert_eq!(checksum, super::rom::checksum(block));
                self.compressed.extend_from_slice(block);
                self.reply(time, op, 0, &ok);
            }
            0x13 => {
                let image = miniz_oxide::inflate::decompress_to_vec_zlib(&self.compressed).unwrap();
                self.flash[..image.len()].copy_from_slice(&image);
                if self.faults.corrupt {
                    self.flash[7] ^= 1;
                }
                let size = u32::from_le_bytes(data[4..8].try_into().unwrap()) as usize;
                let mut answer = md5::hex(&md5::digest(&self.flash[..size])).into_bytes();
                answer.extend_from_slice(&ok);
                self.reply(time, op, 0, &answer);
            }
            _ => self.reply(time, op, 0, &ok),
        }
    }
}

struct Run {
    host: Host,
    chip: Chip,
    trace: Vec<HostOut>,
    reports: Vec<String>,
    end: u64,
}

fn image(len: usize) -> Vec<u8> {
    // Some structure (compressible) and some noise.
    let mut state = 0x1234_5678u32;
    (0..len)
        .map(|i| {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            if i % 3 == 0 {
                (state >> 16) as u8
            } else {
                i as u8
            }
        })
        .collect()
}

fn upload(data: &[u8], baud: u64, en_delay: Option<u64>, faults: Faults) -> Run {
    let mut host = Host::new(data, FLASH, baud).unwrap();
    let mut chip = Chip::new(en_delay, faults);
    let mut trace = Vec::new();
    host.start(5 * MS);
    let mut end = 0;
    while host.outcome() == &Outcome::Running {
        let Some(now) = [host.next_time(), chip.next_time()]
            .into_iter()
            .flatten()
            .min()
        else {
            break;
        };
        end = now;
        while let Some((time, byte)) = chip.out.front().copied() {
            if time > now {
                break;
            }
            chip.out.pop_front();
            host.receive(time, byte);
        }
        if chip.en_rise.is_some_and(|rise| rise <= now) {
            chip.rise(now, &mut host);
        }
        for out in host.run_until(now) {
            match &out {
                HostOut::Pin { time, pin, level } => chip.pin(*time, pin, *level, &mut host),
                HostOut::Tx { time, baud, data } => chip.receive(*time, *baud, data),
            }
            trace.push(out);
        }
        assert!(now < 120_000 * MS, "upload does not end");
    }
    // Let the chip boot after the hard reset.
    while let Some(rise) = chip.en_rise {
        chip.rise(rise, &mut host);
    }
    let reports = host
        .take_reports()
        .into_iter()
        .map(|report| report.text)
        .collect();
    Run {
        host,
        chip,
        trace,
        reports,
        end,
    }
}

#[test]
fn upload_writes_verifies_and_boots_the_new_image() {
    let data = image(20_000);
    let run = upload(&data, ROM_BAUD, Some(EN_RC_DELAY), Faults::default());
    assert_eq!(run.host.outcome(), &Outcome::Done);
    assert_eq!(&run.chip.flash[..data.len()], &data[..]);
    let boots: Vec<Boot> = run.chip.boots.iter().map(|(_, boot)| *boot).collect();
    assert_eq!(boots, [Boot::Download, Boot::Flash]);
    assert_eq!(
        run.reports,
        [
            "reset into download mode",
            "sync",
            "attach flash",
            &format!(
                "erase and write 20000 bytes ({} compressed)",
                run.host.compressed.len()
            ),
            "verify",
            "hard reset",
            "done",
        ]
    );
    // EN starts to charge when DTR is asserted too (5 + 1 + 100 ms); GPIO0
    // is low from 107 ms to 157 ms.
    assert_eq!(run.chip.boots[0].0, 106 * MS + EN_RC_DELAY);
}

#[test]
fn faster_baud_rate_after_sync() {
    let data = image(60_000);
    let slow = upload(&data, ROM_BAUD, Some(EN_RC_DELAY), Faults::default());
    let fast = upload(&data, 921_600, Some(EN_RC_DELAY), Faults::default());
    assert_eq!(fast.host.outcome(), &Outcome::Done);
    assert_eq!(&fast.chip.flash[..data.len()], &data[..]);
    assert_eq!(fast.reports[2], "change baud rate to 921600");
    assert!(fast.end * 3 < slow.end, "{} vs {}", fast.end, slow.end);
}

#[test]
fn upload_is_deterministic() {
    let data = image(5_000);
    let first = upload(&data, 460_800, Some(EN_RC_DELAY), Faults::default());
    let second = upload(&data, 460_800, Some(EN_RC_DELAY), Faults::default());
    assert_eq!(first.trace, second.trace);
    assert_eq!(first.end, second.end);
}

#[test]
fn without_en_capacitor_the_rom_boots_the_flash_emu051() {
    // DTR and RTS change one after the other: both asserted for 1 ms, EN
    // released with GPIO0 still high.
    let run = upload(&image(1000), ROM_BAUD, Some(0), Faults::default());
    assert_eq!(
        run.host.outcome(),
        &Outcome::Failed(Error::UploadSync { ms: 1000 })
    );
    assert_eq!(
        Error::UploadSync { ms: 1000 }.to_string(),
        "no sync from ROM bootloader within 1000 ms"
    );
    assert_eq!(Error::UploadSync { ms: 1000 }.code(), "EMU051");
    assert_eq!(
        run.reports.last().unwrap(),
        "failed step 'reset into download mode': ROM reports \
         boot:0x8 (SPI_FAST_FLASH_BOOT), not download mode; \
         GPIO0 must be low at the rising edge of EN"
    );
    assert_eq!(run.chip.boots[0], (106 * MS, Boot::Flash));
}

#[test]
fn en_not_connected_is_emu051_with_the_reason() {
    let run = upload(&image(1000), ROM_BAUD, None, Faults::default());
    assert_eq!(
        run.host.outcome(),
        &Outcome::Failed(Error::UploadSync { ms: 1000 })
    );
    assert_eq!(
        run.reports.last().unwrap(),
        "failed step 'reset into download mode': EN did not go low when RTS was asserted"
    );
}

#[test]
fn image_larger_than_flash_is_emu052() {
    let error = Host::new(&[0; 4097], 4096, ROM_BAUD).unwrap_err();
    assert_eq!(
        error,
        Error::ImageTooLarge {
            size: 4097,
            flash: 4096
        }
    );
    assert_eq!(error.code(), "EMU052");
    assert_eq!(
        error.to_string(),
        "image 4097 bytes larger than flash 4096 bytes"
    );
    // Boundary: exactly the flash size fits.
    assert!(Host::new(&[0; 4096], 4096, ROM_BAUD).is_ok());
}

#[test]
fn rom_error_status_is_emu053() {
    let faults = Faults {
        fail: Some((0x11, 0x01, 0x07)),
        ..Faults::default()
    };
    let run = upload(&image(3000), ROM_BAUD, Some(EN_RC_DELAY), faults);
    let Outcome::Failed(error) = run.host.outcome() else {
        panic!("{:?}", run.host.outcome());
    };
    assert_eq!(error.code(), "EMU053");
    assert_eq!(
        error.to_string(),
        "ROM bootloader, step 'write flash': FLASH_DEFL_DATA failed with status 0x01 0x07"
    );
}

#[test]
fn missing_reply_is_emu053_after_the_timeout() {
    let faults = Faults {
        silent: Some(0x13),
        ..Faults::default()
    };
    let run = upload(&image(3000), ROM_BAUD, Some(EN_RC_DELAY), faults);
    assert_eq!(
        run.host.outcome(),
        &Outcome::Failed(Error::Rom {
            step: "verify",
            text: "no reply to SPI_FLASH_MD5 within 3000 ms".to_string(),
        })
    );
}

#[test]
fn md5_mismatch_is_emu053() {
    let data = image(3000);
    let faults = Faults {
        corrupt: true,
        ..Faults::default()
    };
    let run = upload(&data, ROM_BAUD, Some(EN_RC_DELAY), faults);
    let mut flash = data.clone();
    flash[7] ^= 1;
    assert_eq!(
        run.host.outcome(),
        &Outcome::Failed(Error::Rom {
            step: "verify",
            text: format!(
                "MD5 mismatch: flash {}, image {}",
                md5::hex(&md5::digest(&flash)),
                md5::hex(&md5::digest(&data))
            ),
        })
    );
    // No hard reset after a failed check.
    assert_eq!(run.chip.boots.len(), 1);
}
