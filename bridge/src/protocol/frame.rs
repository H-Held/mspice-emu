// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! Framing of DRAFT.md section 3: length-prefixed CBOR and JSON lines.

use super::error::{MAX_FRAME, ProtocolError};
use super::item::{self, SyntaxError};
use super::message::{Message, Role};

/// Wire encoding, fixed for a connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoding {
    Cbor,
    Json,
}

impl Encoding {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "cbor" => Some(Self::Cbor),
            "json" => Some(Self::Json),
            _ => None,
        }
    }
}

/// One complete frame on the wire.
pub fn encode(message: &Message, encoding: Encoding) -> Vec<u8> {
    let item = message.to_item();
    match encoding {
        Encoding::Json => {
            let mut line = item::to_json(&item).into_bytes();
            line.push(b'\n');
            line
        }
        Encoding::Cbor => {
            let payload = item::to_cbor(&item);
            let length = u32::try_from(payload.len()).unwrap_or(u32::MAX);
            let mut frame = Vec::with_capacity(payload.len() + 4);
            frame.extend(length.to_be_bytes());
            frame.extend(payload);
            frame
        }
    }
}

/// Decodes one frame payload (CBOR item or JSON line without `\n`).
pub fn decode(payload: &[u8], encoding: Encoding, sender: Role) -> Result<Message, ProtocolError> {
    let item = match encoding {
        Encoding::Cbor => item::from_cbor(payload),
        Encoding::Json => item::from_json(payload),
    }
    .map_err(|error: SyntaxError| ProtocolError::malformed(error.detail()))?;
    Message::from_item(&item, sender)
}

/// Collects bytes and cuts them into frames. Split frames and several frames
/// per read both work.
#[derive(Debug)]
pub struct FrameBuffer {
    encoding: Encoding,
    buffer: Vec<u8>,
}

impl FrameBuffer {
    pub const fn new(encoding: Encoding) -> Self {
        Self {
            encoding,
            buffer: Vec::new(),
        }
    }

    pub fn push(&mut self, bytes: &[u8]) {
        self.buffer.extend_from_slice(bytes);
    }

    /// `true` while a frame has started but is not complete (`T_FRAME`
    /// runs).
    pub fn partial(&self) -> bool {
        !self.buffer.is_empty()
    }

    /// Next complete payload, `None` if more bytes are needed. Errors:
    /// `P0004` (`length 0`, `empty line`), `P0005`.
    pub fn next_frame(&mut self) -> Result<Option<Vec<u8>>, ProtocolError> {
        match self.encoding {
            Encoding::Cbor => {
                let Some(header) = self.buffer.first_chunk::<4>() else {
                    return Ok(None);
                };
                let length = u32::from_be_bytes(*header) as usize;
                if length == 0 {
                    return Err(ProtocolError::malformed("length 0"));
                }
                // Checked on the header alone: no payload byte is read.
                if length > MAX_FRAME {
                    return Err(ProtocolError::oversized());
                }
                if self.buffer.len() < 4 + length {
                    return Ok(None);
                }
                let payload = self.buffer[4..4 + length].to_vec();
                self.buffer.drain(..4 + length);
                Ok(Some(payload))
            }
            Encoding::Json => {
                let Some(end) = self.buffer.iter().position(|byte| *byte == b'\n') else {
                    // A '\r' at MAX_FRAME + 1 may still be followed by '\n'.
                    let pending_cr =
                        self.buffer.len() == MAX_FRAME + 1 && self.buffer.last() == Some(&b'\r');
                    if self.buffer.len() > MAX_FRAME && !pending_cr {
                        return Err(ProtocolError::oversized());
                    }
                    return Ok(None);
                };
                let mut line: Vec<u8> = self.buffer.drain(..=end).collect();
                line.pop();
                if line.last() == Some(&b'\r') {
                    line.pop();
                }
                if line.len() > MAX_FRAME {
                    return Err(ProtocolError::oversized());
                }
                if line.is_empty() {
                    return Err(ProtocolError::malformed("empty line"));
                }
                Ok(Some(line))
            }
        }
    }
}
