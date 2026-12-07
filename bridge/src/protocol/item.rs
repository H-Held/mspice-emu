// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! Data model shared by both encodings (DRAFT.md section 4) and the two
//! codecs. Own code, no third-party crate: the draft is strict (no tags,
//! definite lengths, no trailing bytes) and the subset is small.

use std::fmt::Write as _;

/// One decoded data item.
#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    /// Integer without fraction (JSON) or major type 0/1 (CBOR).
    Int(i128),
    Float(f64),
    Bool(bool),
    /// JSON `null`, CBOR simple 22/23. Allowed in no field.
    Null,
    Text(String),
    /// CBOR byte string. Allowed in no field.
    Bytes(Vec<u8>),
    List(Vec<Item>),
    /// Keys in wire order. Keys are unique.
    Map(Vec<(String, Item)>),
}

/// Deepest nesting accepted. Messages need 4.
const MAX_DEPTH: usize = 32;

/// Why a payload is not one valid item. Mapped to the P0004 details.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyntaxError {
    NotJson,
    NotCbor,
    CborTag,
}

impl SyntaxError {
    pub const fn detail(self) -> &'static str {
        match self {
            Self::NotJson => "not valid JSON",
            Self::NotCbor => "not valid CBOR",
            Self::CborTag => "CBOR tag not allowed",
        }
    }
}

fn push_unique(
    map: &mut Vec<(String, Item)>,
    key: String,
    value: Item,
    error: SyntaxError,
) -> Result<(), SyntaxError> {
    // Duplicate keys: not one valid item (decision 2026-12-07, draft silent).
    if map.iter().any(|(existing, _)| *existing == key) {
        return Err(error);
    }
    map.push((key, value));
    Ok(())
}

// ---------------------------------------------------------------- JSON

/// Parses one JSON text (RFC 8259) without the line end.
pub fn from_json(bytes: &[u8]) -> Result<Item, SyntaxError> {
    let text = std::str::from_utf8(bytes).map_err(|_| SyntaxError::NotJson)?;
    let mut parser = JsonParser {
        bytes: text.as_bytes(),
        pos: 0,
    };
    parser.skip_ws();
    let item = parser.value(0)?;
    parser.skip_ws();
    if parser.pos == parser.bytes.len() {
        Ok(item)
    } else {
        Err(SyntaxError::NotJson)
    }
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl JsonParser<'_> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.pos += 1;
        }
    }

    fn expect(&mut self, byte: u8) -> Result<(), SyntaxError> {
        if self.peek() == Some(byte) {
            self.pos += 1;
            Ok(())
        } else {
            Err(SyntaxError::NotJson)
        }
    }

    fn literal(&mut self, word: &str, item: Item) -> Result<Item, SyntaxError> {
        if self.bytes[self.pos..].starts_with(word.as_bytes()) {
            self.pos += word.len();
            Ok(item)
        } else {
            Err(SyntaxError::NotJson)
        }
    }

    fn value(&mut self, depth: usize) -> Result<Item, SyntaxError> {
        if depth > MAX_DEPTH {
            return Err(SyntaxError::NotJson);
        }
        match self.peek() {
            Some(b'{') => self.object(depth),
            Some(b'[') => self.array(depth),
            Some(b'"') => self.string().map(Item::Text),
            Some(b't') => self.literal("true", Item::Bool(true)),
            Some(b'f') => self.literal("false", Item::Bool(false)),
            Some(b'n') => self.literal("null", Item::Null),
            Some(b'-' | b'0'..=b'9') => self.number(),
            _ => Err(SyntaxError::NotJson),
        }
    }

    fn object(&mut self, depth: usize) -> Result<Item, SyntaxError> {
        self.expect(b'{')?;
        let mut map = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(Item::Map(map));
        }
        loop {
            self.skip_ws();
            let key = self.string()?;
            self.skip_ws();
            self.expect(b':')?;
            self.skip_ws();
            let value = self.value(depth + 1)?;
            push_unique(&mut map, key, value, SyntaxError::NotJson)?;
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(Item::Map(map));
                }
                _ => return Err(SyntaxError::NotJson),
            }
        }
    }

    fn array(&mut self, depth: usize) -> Result<Item, SyntaxError> {
        self.expect(b'[')?;
        let mut list = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(Item::List(list));
        }
        loop {
            self.skip_ws();
            list.push(self.value(depth + 1)?);
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(Item::List(list));
                }
                _ => return Err(SyntaxError::NotJson),
            }
        }
    }

    fn hex4(&mut self) -> Result<u32, SyntaxError> {
        let digits = self
            .bytes
            .get(self.pos..self.pos + 4)
            .ok_or(SyntaxError::NotJson)?;
        let text = std::str::from_utf8(digits).map_err(|_| SyntaxError::NotJson)?;
        if !text.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(SyntaxError::NotJson);
        }
        self.pos += 4;
        u32::from_str_radix(text, 16).map_err(|_| SyntaxError::NotJson)
    }

    fn string(&mut self) -> Result<String, SyntaxError> {
        self.expect(b'"')?;
        let mut out = String::new();
        loop {
            let start = self.pos;
            while let Some(byte) = self.peek() {
                if byte == b'"' || byte == b'\\' || byte < 0x20 {
                    break;
                }
                self.pos += 1;
            }
            // Input is valid UTF-8 and the run ends at an ASCII byte.
            out.push_str(
                std::str::from_utf8(&self.bytes[start..self.pos])
                    .map_err(|_| SyntaxError::NotJson)?,
            );
            match self.peek() {
                Some(b'"') => {
                    self.pos += 1;
                    return Ok(out);
                }
                Some(b'\\') => {
                    self.pos += 1;
                    let escape = self.peek().ok_or(SyntaxError::NotJson)?;
                    self.pos += 1;
                    match escape {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{8}'),
                        b'f' => out.push('\u{c}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => out.push(self.unicode_escape()?),
                        _ => return Err(SyntaxError::NotJson),
                    }
                }
                // Control character or end of input.
                _ => return Err(SyntaxError::NotJson),
            }
        }
    }

    fn unicode_escape(&mut self) -> Result<char, SyntaxError> {
        let first = self.hex4()?;
        let code = if (0xD800..0xDC00).contains(&first) {
            if !self.bytes[self.pos..].starts_with(b"\\u") {
                return Err(SyntaxError::NotJson);
            }
            self.pos += 2;
            let second = self.hex4()?;
            if !(0xDC00..0xE000).contains(&second) {
                return Err(SyntaxError::NotJson);
            }
            0x10000 + ((first - 0xD800) << 10) + (second - 0xDC00)
        } else {
            first
        };
        char::from_u32(code).ok_or(SyntaxError::NotJson)
    }

    fn digits(&mut self) -> usize {
        let start = self.pos;
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.pos += 1;
        }
        self.pos - start
    }

    fn number(&mut self) -> Result<Item, SyntaxError> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        let int_start = self.pos;
        let count = self.digits();
        if count == 0 || (count > 1 && self.bytes[int_start] == b'0') {
            return Err(SyntaxError::NotJson);
        }
        let mut integer = true;
        if self.peek() == Some(b'.') {
            integer = false;
            self.pos += 1;
            if self.digits() == 0 {
                return Err(SyntaxError::NotJson);
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            integer = false;
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            if self.digits() == 0 {
                return Err(SyntaxError::NotJson);
            }
        }
        let text =
            std::str::from_utf8(&self.bytes[start..self.pos]).map_err(|_| SyntaxError::NotJson)?;
        if integer && let Ok(value) = text.parse::<i128>() {
            return Ok(Item::Int(value));
        }
        let value: f64 = text.parse().map_err(|_| SyntaxError::NotJson)?;
        if value.is_finite() {
            Ok(Item::Float(value))
        } else {
            Err(SyntaxError::NotJson)
        }
    }
}

/// Writes one item as compact JSON (no line end). `Bytes` and non-finite
/// floats have no JSON form and are written as `null`; messages never hold
/// them.
pub fn to_json(item: &Item) -> String {
    let mut out = String::new();
    write_json(item, &mut out);
    out
}

fn write_json(item: &Item, out: &mut String) {
    match item {
        Item::Int(value) => {
            let _ = write!(out, "{value}");
        }
        Item::Float(value) if value.is_finite() => {
            // Debug form: shortest exact, always with '.' or exponent.
            let _ = write!(out, "{value:?}");
        }
        Item::Float(_) | Item::Null | Item::Bytes(_) => out.push_str("null"),
        Item::Bool(value) => out.push_str(if *value { "true" } else { "false" }),
        Item::Text(text) => write_json_string(text, out),
        Item::List(list) => {
            out.push('[');
            for (index, value) in list.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                write_json(value, out);
            }
            out.push(']');
        }
        Item::Map(map) => {
            out.push('{');
            for (index, (key, value)) in map.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                write_json_string(key, out);
                out.push(':');
                write_json(value, out);
            }
            out.push('}');
        }
    }
}

fn write_json_string(text: &str, out: &mut String) {
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ch if (ch as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", ch as u32);
            }
            ch => out.push(ch),
        }
    }
    out.push('"');
}

// ---------------------------------------------------------------- CBOR

/// Parses exactly one CBOR data item (RFC 8949) with the draft's limits:
/// definite lengths, no tags, text map keys, no trailing bytes.
pub fn from_cbor(bytes: &[u8]) -> Result<Item, SyntaxError> {
    let mut parser = CborParser { bytes, pos: 0 };
    let item = parser.item(0)?;
    if parser.pos == bytes.len() {
        Ok(item)
    } else {
        Err(SyntaxError::NotCbor)
    }
}

struct CborParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl CborParser<'_> {
    fn take(&mut self, count: usize) -> Result<&[u8], SyntaxError> {
        let end = self.pos.checked_add(count).ok_or(SyntaxError::NotCbor)?;
        let slice = self.bytes.get(self.pos..end).ok_or(SyntaxError::NotCbor)?;
        self.pos = end;
        Ok(slice)
    }

    fn argument(&mut self, info: u8) -> Result<u64, SyntaxError> {
        let width = match info {
            0..=23 => return Ok(u64::from(info)),
            24 => 1,
            25 => 2,
            26 => 4,
            27 => 8,
            // 28..30 reserved, 31 indefinite length: not allowed.
            _ => return Err(SyntaxError::NotCbor),
        };
        let mut value = 0u64;
        for byte in self.take(width)? {
            value = (value << 8) | u64::from(*byte);
        }
        Ok(value)
    }

    fn length(&mut self, info: u8) -> Result<usize, SyntaxError> {
        let length = usize::try_from(self.argument(info)?).map_err(|_| SyntaxError::NotCbor)?;
        // Every element needs at least one byte: rejects absurd lengths
        // before any allocation.
        if length > self.bytes.len() - self.pos {
            return Err(SyntaxError::NotCbor);
        }
        Ok(length)
    }

    fn text(&mut self, info: u8) -> Result<String, SyntaxError> {
        let length = self.length(info)?;
        let raw = self.take(length)?;
        String::from_utf8(raw.to_vec()).map_err(|_| SyntaxError::NotCbor)
    }

    fn item(&mut self, depth: usize) -> Result<Item, SyntaxError> {
        if depth > MAX_DEPTH {
            return Err(SyntaxError::NotCbor);
        }
        let initial = *self.take(1)?.first().ok_or(SyntaxError::NotCbor)?;
        let major = initial >> 5;
        let info = initial & 0x1f;
        match major {
            0 => Ok(Item::Int(i128::from(self.argument(info)?))),
            1 => Ok(Item::Int(-1 - i128::from(self.argument(info)?))),
            2 => {
                let length = self.length(info)?;
                Ok(Item::Bytes(self.take(length)?.to_vec()))
            }
            3 => self.text(info).map(Item::Text),
            4 => {
                let length = self.length(info)?;
                let mut list = Vec::with_capacity(length);
                for _ in 0..length {
                    list.push(self.item(depth + 1)?);
                }
                Ok(Item::List(list))
            }
            5 => {
                let length = self.length(info)?;
                let mut map = Vec::with_capacity(length);
                for _ in 0..length {
                    let key_initial = *self.bytes.get(self.pos).ok_or(SyntaxError::NotCbor)?;
                    if key_initial >> 5 == 6 {
                        return Err(SyntaxError::CborTag);
                    }
                    // Data model: text keys only.
                    if key_initial >> 5 != 3 {
                        return Err(SyntaxError::NotCbor);
                    }
                    self.pos += 1;
                    let key = self.text(key_initial & 0x1f)?;
                    let value = self.item(depth + 1)?;
                    push_unique(&mut map, key, value, SyntaxError::NotCbor)?;
                }
                Ok(Item::Map(map))
            }
            6 => Err(SyntaxError::CborTag),
            _ => self.simple(info),
        }
    }

    fn simple(&mut self, info: u8) -> Result<Item, SyntaxError> {
        match info {
            20 => Ok(Item::Bool(false)),
            21 => Ok(Item::Bool(true)),
            22 | 23 => Ok(Item::Null),
            25 => {
                let raw = self.take(2)?;
                Ok(Item::Float(half_to_f64(u16::from_be_bytes([
                    raw[0], raw[1],
                ]))))
            }
            26 => {
                let raw = self.take(4)?;
                Ok(Item::Float(f64::from(f32::from_be_bytes([
                    raw[0], raw[1], raw[2], raw[3],
                ]))))
            }
            27 => {
                let raw = self.take(8)?;
                let mut bits = [0u8; 8];
                bits.copy_from_slice(raw);
                Ok(Item::Float(f64::from_be_bytes(bits)))
            }
            _ => Err(SyntaxError::NotCbor),
        }
    }
}

fn half_to_f64(bits: u16) -> f64 {
    let sign = if bits & 0x8000 == 0 { 1.0 } else { -1.0 };
    let exponent = i32::from((bits >> 10) & 0x1f);
    let mantissa = f64::from(bits & 0x3ff);
    let magnitude = match exponent {
        0 => mantissa * 2f64.powi(-24),
        31 if mantissa == 0.0 => f64::INFINITY,
        31 => f64::NAN,
        _ => (1.0 + mantissa / 1024.0) * 2f64.powi(exponent - 15),
    };
    sign * magnitude
}

/// Writes one item as CBOR: shortest heads, definite lengths, floats always
/// as float64.
pub fn to_cbor(item: &Item) -> Vec<u8> {
    let mut out = Vec::new();
    write_cbor(item, &mut out);
    out
}

fn head(major: u8, value: u64, out: &mut Vec<u8>) {
    let major = major << 5;
    // Each arm's range proves the narrowing cast is exact.
    #[allow(clippy::cast_possible_truncation)]
    match value {
        0..=23 => out.push(major | value as u8),
        24..=0xff => out.extend([major | 24, value as u8]),
        0x100..=0xffff => {
            out.push(major | 25);
            out.extend((value as u16).to_be_bytes());
        }
        0x1_0000..=0xffff_ffff => {
            out.push(major | 26);
            out.extend((value as u32).to_be_bytes());
        }
        _ => {
            out.push(major | 27);
            out.extend(value.to_be_bytes());
        }
    }
}

fn write_cbor(item: &Item, out: &mut Vec<u8>) {
    match item {
        Item::Int(value) => match u64::try_from(*value) {
            Ok(positive) => head(0, positive, out),
            // Messages hold no integer below -2^64.
            Err(_) => head(1, u64::try_from(-1 - *value).unwrap_or(u64::MAX), out),
        },
        Item::Float(value) => {
            out.push(0xfb);
            out.extend(value.to_be_bytes());
        }
        Item::Bool(false) => out.push(0xf4),
        Item::Bool(true) => out.push(0xf5),
        Item::Null => out.push(0xf6),
        Item::Text(text) => {
            head(3, text.len() as u64, out);
            out.extend(text.as_bytes());
        }
        Item::Bytes(bytes) => {
            head(2, bytes.len() as u64, out);
            out.extend(bytes);
        }
        Item::List(list) => {
            head(4, list.len() as u64, out);
            for value in list {
                write_cbor(value, out);
            }
        }
        Item::Map(map) => {
            head(5, map.len() as u64, out);
            for (key, value) in map {
                head(3, key.len() as u64, out);
                out.extend(key.as_bytes());
                write_cbor(value, out);
            }
        }
    }
}
