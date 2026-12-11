// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! Packets of the ESP ROM serial bootloader (esptool's `loader.py`): SLIP
//! frames, command `00 op len(2) checksum(4) data`, reply `01 op len(2)
//! value(4) data`; the data of a reply ends with status and reason bytes.

const END: u8 = 0xC0;
const ESC: u8 = 0xDB;
const ESC_END: u8 = 0xDC;
const ESC_ESC: u8 = 0xDD;
/// Seed of the data checksum (esptool `ESP_CHECKSUM_MAGIC`).
const CHECKSUM_SEED: u8 = 0xEF;

/// Payload of SYNC.
pub const SYNC_DATA: [u8; 36] = {
    let mut data = [0x55; 36];
    data[0] = 0x07;
    data[1] = 0x07;
    data[2] = 0x12;
    data[3] = 0x20;
    data
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Op {
    Sync = 0x08,
    SpiSetParams = 0x0B,
    SpiAttach = 0x0D,
    ChangeBaudrate = 0x0F,
    FlashDeflBegin = 0x10,
    FlashDeflData = 0x11,
    SpiFlashMd5 = 0x13,
}

impl Op {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Sync => "SYNC",
            Self::SpiSetParams => "SPI_SET_PARAMS",
            Self::SpiAttach => "SPI_ATTACH",
            Self::ChangeBaudrate => "CHANGE_BAUDRATE",
            Self::FlashDeflBegin => "FLASH_DEFL_BEGIN",
            Self::FlashDeflData => "FLASH_DEFL_DATA",
            Self::SpiFlashMd5 => "SPI_FLASH_MD5",
        }
    }
}

/// Little-endian 32-bit words.
pub fn words(values: &[u32]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect()
}

/// XOR of `data` seeded with 0xEF (only `FLASH_*_DATA` uses it).
pub fn checksum(data: &[u8]) -> u32 {
    u32::from(data.iter().fold(CHECKSUM_SEED, |state, byte| state ^ byte))
}

/// SLIP frame of command `op` with checksum 0.
pub fn command(op: Op, data: &[u8]) -> Vec<u8> {
    command_with_checksum(op, data, 0)
}

pub fn command_with_checksum(op: Op, data: &[u8], checksum: u32) -> Vec<u8> {
    let mut packet = vec![0x00, op as u8];
    // Commands here carry at most 16 + 1024 bytes.
    packet.extend_from_slice(&(data.len() as u16).to_le_bytes());
    packet.extend_from_slice(&checksum.to_le_bytes());
    packet.extend_from_slice(data);
    slip(&packet)
}

/// `C0`, escaped `packet`, `C0`.
pub fn slip(packet: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(packet.len() + 8);
    out.push(END);
    for byte in packet {
        match *byte {
            END => out.extend_from_slice(&[ESC, ESC_END]),
            ESC => out.extend_from_slice(&[ESC, ESC_ESC]),
            other => out.push(other),
        }
    }
    out.push(END);
    out
}

/// One byte through [`SlipDecoder`].
#[derive(Debug, PartialEq, Eq)]
pub enum Decoded {
    /// Byte outside a frame (ROM text).
    Text(u8),
    /// A frame ended here.
    Frame(Vec<u8>),
    None,
}

#[derive(Clone, Debug, Default)]
pub struct SlipDecoder {
    frame: Option<Vec<u8>>,
    escape: bool,
}

impl SlipDecoder {
    pub fn push(&mut self, byte: u8) -> Decoded {
        let Some(frame) = &mut self.frame else {
            if byte == END {
                self.frame = Some(Vec::new());
                return Decoded::None;
            }
            return Decoded::Text(byte);
        };
        if self.escape {
            self.escape = false;
            frame.push(match byte {
                ESC_END => END,
                ESC_ESC => ESC,
                other => other,
            });
            return Decoded::None;
        }
        match byte {
            ESC => self.escape = true,
            // `C0 C0`: an empty frame; the second `C0` starts the next one.
            END if frame.is_empty() => {}
            END => {
                let done = std::mem::take(frame);
                self.frame = None;
                return Decoded::Frame(done);
            }
            other => frame.push(other),
        }
        Decoded::None
    }
}

/// A reply of the ROM.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reply {
    pub op: u8,
    pub data: Vec<u8>,
}

impl Reply {
    /// `None` for a frame that is no reply (direction byte not 1, short).
    pub fn parse(frame: &[u8]) -> Option<Self> {
        if frame.len() < 8 || frame[0] != 0x01 {
            return None;
        }
        let size = usize::from(u16::from_le_bytes([frame[2], frame[3]]));
        let data = frame.get(8..8 + size)?.to_vec();
        Some(Self { op: frame[1], data })
    }

    /// `(status, reason)` if the command failed: the two bytes after
    /// `data_len` bytes of result data (esptool `check_command`); a reply
    /// too short for them is a failure with status 0xFF.
    pub fn failure(&self, data_len: usize) -> Option<(u8, u8)> {
        match self.data.get(data_len..data_len + 2) {
            Some([0, _]) => None,
            Some([status, reason]) => Some((*status, *reason)),
            _ => Some((0xFF, 0xFF)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sync_command_is_esptools_frame() {
        // Bytes from an esptool v5.7.0 trace (`Write 46 bytes`).
        let mut expected = vec![0xC0, 0x00, 0x08, 0x24, 0x00, 0, 0, 0, 0];
        expected.extend_from_slice(&SYNC_DATA);
        expected.push(0xC0);
        assert_eq!(command(Op::Sync, &SYNC_DATA), expected);
        assert_eq!(expected.len(), 46);
    }

    #[test]
    fn slip_escapes_and_decodes_back() {
        let packet = [0x01, 0xC0, 0xDB, 0x02];
        let framed = slip(&packet);
        assert_eq!(framed, [0xC0, 0x01, 0xDB, 0xDC, 0xDB, 0xDD, 0x02, 0xC0]);
        let mut decoder = SlipDecoder::default();
        let mut got = Vec::new();
        for byte in b"hi".iter().chain(&framed) {
            match decoder.push(*byte) {
                Decoded::Text(byte) => got.push(format!("text {byte}")),
                Decoded::Frame(frame) => got.push(format!("frame {frame:?}")),
                Decoded::None => {}
            }
        }
        assert_eq!(got, ["text 104", "text 105", "frame [1, 192, 219, 2]"]);
    }

    #[test]
    fn checksum_is_xor_seeded_with_0xef() {
        assert_eq!(checksum(&[]), 0xEF);
        assert_eq!(checksum(&[0xEF]), 0);
        assert_eq!(checksum(&[1, 2, 4]), 0xEF ^ 7);
    }

    #[test]
    fn reply_status_and_short_replies() {
        // SYNC reply of the ESP32-S3 ROM (trace): value 0x20120707, data 4
        // bytes, status 0.
        let ok = Reply::parse(&[1, 8, 4, 0, 7, 7, 0x12, 0x20, 0, 0, 0, 0]).unwrap();
        assert_eq!((ok.op, ok.failure(0)), (8, None));
        let failed = Reply::parse(&[1, 0x11, 4, 0, 0, 0, 0, 0, 1, 7, 0, 0]).unwrap();
        assert_eq!(failed.failure(0), Some((1, 7)));
        // Negative: no reply, size larger than the frame, no status bytes.
        assert_eq!(Reply::parse(&[0, 8, 0, 0, 0, 0, 0, 0]), None);
        assert_eq!(Reply::parse(&[1, 8, 9, 0, 0, 0, 0, 0, 0]), None);
        let short = Reply::parse(&[1, 0x13, 2, 0, 0, 0, 0, 0, 0, 0]).unwrap();
        assert_eq!(short.failure(32), Some((0xFF, 0xFF)));
    }
}
