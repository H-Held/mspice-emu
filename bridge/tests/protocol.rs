// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! Protocol tests against MSpice `docs/protocol/DRAFT.md` (protocol 0,
//! MSpice `dev` 296d788). Examples are copied from the draft verbatim
//! (formatted ones joined to one line).

// clippy.toml covers only test functions, not their helpers.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod client;

use std::thread;
use std::time::{Duration, Instant};

use client::{Client, Got, STEP};
use mspice_emu_bridge::protocol::item::{Item, from_cbor, from_json, to_cbor, to_json};
use mspice_emu_bridge::protocol::{
    ByeReason, Code, Encoding, Endpoint, Failure, FrameBuffer, MAX_FRAME, MESSAGE_TYPES, Message,
    Mode, PinInfo, ProtocolError, Role, State, TargetInfo, decode, encode,
};
use mspice_emu_bridge::session::{self, SessionEnd};
use mspice_emu_bridge::transport::{ListenSpec, Listener};
use mspice_emu_bridge::{Script, ScriptedMcu};

use Role::{Endpoint as P, Engine as E};

/// Every valid example of DRAFT.md: sender and JSON.
const EXAMPLES: &[(Role, &str)] = &[
    // 9.1
    (
        E,
        r#"{"type": "hello", "role": "engine", "protocol": {"min": 0, "max": 0}, "software": {"name": "mspice", "version": "0.4.0"}, "capabilities": ["pwm", "pulses", "sample", "uart", "checkpoint"], "timeout_ms": 10000}"#,
    ),
    (
        P,
        r#"{"type": "hello", "role": "endpoint", "protocol": {"min": 0, "max": 0}, "selected": 0, "software": {"name": "mspice-emu", "version": "0.2.0"}, "capabilities": ["pwm", "sample", "uart"], "targets": [{"id": "scripted", "name": "Scripted test microcontroller", "resolution_ps": 62500, "pins": [{"name": "PB5", "modes": ["out"]}, {"name": "PD2", "modes": ["in"]}, {"name": "PC0", "modes": ["adc", "in"]}]}]}"#,
    ),
    // 9.2 to 9.13
    (
        E,
        r#"{"type": "pinmap", "target": "scripted", "pins": [{"pin": "PB5", "node": "led_anode", "mode": "out"}, {"pin": "PD2", "node": "button", "mode": "in", "v_il": 1.5, "v_ih": 3.0}, {"pin": "PC0", "node": "sensor", "mode": "adc"}]}"#,
    ),
    (E, r#"{"type": "advance", "until": 1000000000}"#),
    (
        P,
        r#"{"type": "stopped", "at": 250000000, "reason": "event"}"#,
    ),
    (
        P,
        r#"{"type": "edge", "t": 250000000, "pin": "PB5", "level": 1}"#,
    ),
    (
        P,
        r#"{"type": "pwm", "t": 500000000, "channel": "timer1_a", "pin": "PB5", "period_ps": 40000000, "high_ps": 10000000, "polarity": "high"}"#,
    ),
    (
        P,
        r#"{"type": "pulses", "t": 750000000, "channel": "rmt0", "pin": "PB5", "items": [[1, 400000], [0, 850000], [1, 800000], [0, 450000]], "idle": 0}"#,
    ),
    (
        P,
        r#"{"type": "sample", "id": 7, "t": 600000000, "pin": "PC0"}"#,
    ),
    (
        E,
        r#"{"type": "value", "id": 7, "t": 600000000, "pin": "PC0", "volts": 1.65}"#,
    ),
    (
        P,
        r#"{"type": "uart", "t": 800000000, "pin": "PB5", "baud": 115200, "format": "8N1", "data": [72, 105, 10]}"#,
    ),
    (P, r#"{"type": "checkpoint", "id": 3, "at": 250000000}"#),
    (P, r#"{"type": "restore", "id": 3, "at": 250000000}"#),
    (
        P,
        r#"{"type": "bye", "reason": "error", "code": "P0002", "text": "unknown pin 'PB9' for target 'scripted'"}"#,
    ),
    // 9.14 (emu#028).
    (
        P,
        r#"{"type": "power", "t": 1000, "domain": "cpu", "state": "light_sleep", "clock_hz": 80000000}"#,
    ),
    // 10.1: every complete valid line.
    (
        E,
        r#"{"type":"hello","role":"engine","protocol":{"min":0,"max":0},"software":{"name":"mspice","version":"0.4.0"},"capabilities":[],"timeout_ms":10000}"#,
    ),
    (
        P,
        r#"{"type":"bye","reason":"error","code":"P0001","text":"no common protocol version: engine supports 0..0, endpoint supports 1..2"}"#,
    ),
    (
        E,
        r#"{"type":"pinmap","target":"scripted","pins":[{"pin":"PB9","node":"led","mode":"out"}]}"#,
    ),
    (E, r#"{"type":"advance","until":500000000}"#),
    (P, r#"{"type":"edge","t":200000000,"pin":"PB5","level":0}"#),
    (
        E,
        r#"{"type":"bye","reason":"error","code":"P0003","text":"time 200000000 ps is before the start of the granted horizon 250000000 ps"}"#,
    ),
    (
        E,
        r#"{"type":"bye","reason":"error","code":"P0004","text":"malformed frame: missing field 'level' in 'edge'"}"#,
    ),
    (
        E,
        r#"{"type":"bye","reason":"error","code":"P0005","text":"frame exceeds the maximum of 1048576 bytes"}"#,
    ),
    (
        E,
        r#"{"type":"bye","reason":"error","code":"P0006","text":"timeout: no reply to 'advance' within 10000 ms"}"#,
    ),
    (P, r#"{"type":"edge","t":500062500,"pin":"PB5","level":1}"#),
    (
        E,
        r#"{"type":"bye","reason":"error","code":"P0007","text":"time 500062500 ps is after the end of the granted horizon 500000000 ps"}"#,
    ),
    (E, r#"{"type":"advance","until":1000}"#),
    (
        P,
        r#"{"type":"bye","reason":"error","code":"P0008","text":"unexpected message 'advance' in state 'ready'"}"#,
    ),
    (E, r#"{"type":"checkpoint","id":1}"#),
    (
        P,
        r#"{"type":"bye","reason":"error","code":"P0009","text":"message 'checkpoint' needs capability 'checkpoint', which was not agreed"}"#,
    ),
    (
        E,
        r#"{"type":"bye","reason":"error","code":"P0010","text":"invalid value for 'level' in 'edge': must be 0 or 1"}"#,
    ),
    (E, r#"{"type":"restore","id":9}"#),
    (
        P,
        r#"{"type":"bye","reason":"error","code":"P0011","text":"unknown checkpoint 9"}"#,
    ),
    (
        E,
        r#"{"type":"pinmap","target":"esp32s3","pins":[{"pin":"GPIO2","node":"led","mode":"out"}]}"#,
    ),
    (
        P,
        r#"{"type":"bye","reason":"error","code":"P0012","text":"unknown target 'esp32s3'"}"#,
    ),
    (
        P,
        r#"{"type":"bye","reason":"error","code":"P0013","text":"only one client at a time"}"#,
    ),
    // `bye` `done` (9.13 has no example; table only).
    (E, r#"{"type":"bye","reason":"done"}"#),
];

/// Map keys sorted, recursively: field order is free (section 4).
fn canonical(item: &Item) -> Item {
    match item {
        Item::Map(map) => {
            let mut sorted: Vec<_> = map
                .iter()
                .map(|(key, value)| (key.clone(), canonical(value)))
                .collect();
            sorted.sort_by(|a, b| a.0.cmp(&b.0));
            Item::Map(sorted)
        }
        Item::List(list) => Item::List(list.iter().map(canonical).collect()),
        other => other.clone(),
    }
}

#[test]
fn roundtrip_all_messages_and_draft_examples() {
    let mut seen = Vec::new();
    for (sender, json) in EXAMPLES {
        let item = from_json(json.as_bytes()).unwrap();
        let message =
            Message::from_item(&item, *sender).unwrap_or_else(|error| panic!("{json}: {error}"));
        // Unchanged: same fields and values as the draft example.
        assert_eq!(canonical(&message.to_item()), canonical(&item), "{json}");
        for encoding in [Encoding::Json, Encoding::Cbor] {
            let frame = encode(&message, encoding);
            let payload = match encoding {
                Encoding::Json => &frame[..frame.len() - 1],
                Encoding::Cbor => &frame[4..],
            };
            assert_eq!(
                decode(payload, encoding, *sender).unwrap(),
                message,
                "{json}"
            );
        }
        seen.push(message.type_name());
    }
    for name in MESSAGE_TYPES {
        assert!(seen.contains(&name), "no example for '{name}'");
    }
    // Test-Change TC-028-1: 13 -> 14, `power` added by MSpice#097 (emu#028).
    assert_eq!(MESSAGE_TYPES.len(), 14);
}

#[test]
fn roundtrip_cbor_and_json_items() {
    let item = from_json(
        r#"{"a":[0,1,23,24,255,256,65535,65536,4294967296,-1,-25],"b":1.5,"c":-0.0,"d":true,"e":false,"f":"ä\"\\\n","g":{}}"#
            .as_bytes(),
    )
    .unwrap();
    assert_eq!(from_cbor(&to_cbor(&item)).unwrap(), item);
    assert_eq!(from_json(to_json(&item).as_bytes()).unwrap(), item);
    // Header of a 300-byte payload (draft 3.1).
    let message = Message::Bye(ByeReason::Error {
        code: "P0004".to_string(),
        text: "x".repeat(300 - 42),
    });
    let frame = encode(&message, Encoding::Cbor);
    assert_eq!(&frame[..4], &[0, 0, 1, 0x2c], "payload {}", frame.len() - 4);
}

fn decode_json(sender: Role, json: &str) -> Result<Message, ProtocolError> {
    decode(json.as_bytes(), Encoding::Json, sender)
}

#[test]
fn decode_rejects_with_exact_text() {
    let cases: &[(Role, &str, &str)] = &[
        (
            P,
            r#"{"type":"edge","t":300000000,"pin":"PB5"}"#,
            "P0004: malformed frame: missing field 'level' in 'edge'",
        ),
        (
            P,
            r#"{"type":"edge","t":300000000,"pin":"PB5","level":2}"#,
            "P0010: invalid value for 'level' in 'edge': must be 0 or 1",
        ),
        (
            E,
            r#"{"type":"jump","until":5}"#,
            "P0004: malformed frame: unknown message type 'jump'",
        ),
        (
            E,
            r#"{"until":5}"#,
            "P0004: malformed frame: missing field 'type'",
        ),
        (E, r#"[1,2]"#, "P0004: malformed frame: not a map"),
        (
            E,
            r#"{"type":"advance","until":"5"}"#,
            "P0004: malformed frame: field 'until' in 'advance' has wrong type",
        ),
        (
            E,
            r#"{"type":"advance","until":5.0}"#,
            "P0004: malformed frame: field 'until' in 'advance' has wrong type",
        ),
        (
            E,
            r#"{"type":"advance","until":-5}"#,
            "P0004: malformed frame: field 'until' in 'advance' has wrong type",
        ),
        (
            E,
            r#"{"type":"advance","until":5,"speed":2}"#,
            "P0004: malformed frame: unknown field 'speed' in 'advance'",
        ),
        (
            E,
            r#"{"type":"advance","until":9223372036854775808}"#,
            "P0010: invalid value for 'until' in 'advance': must be at most 9223372036854775807",
        ),
        (
            E,
            r#"{"type":"advance","until":5"#,
            "P0004: malformed frame: not valid JSON",
        ),
        (
            E,
            r#"{"type":"advance","until":5,"until":6}"#,
            "P0004: malformed frame: not valid JSON",
        ),
        (
            E,
            "{\"type\":\"advance\",\"until\":5}\u{0}",
            "P0004: malformed frame: not valid JSON",
        ),
        (
            E,
            r#"{"type":"hello","role":"engine","protocol":{"min":0},"software":{"name":"m","version":"1"},"capabilities":[],"timeout_ms":100}"#,
            "P0004: malformed frame: missing field 'protocol.max' in 'hello'",
        ),
        (
            E,
            r#"{"type":"hello","role":"engine","protocol":{"min":0,"max":0},"software":{"name":"m","version":"1"},"capabilities":[]}"#,
            "P0004: malformed frame: missing field 'timeout_ms' in 'hello'",
        ),
        (
            E,
            r#"{"type":"hello","role":"engine","protocol":{"min":0,"max":0},"software":{"name":"m","version":"1"},"capabilities":[],"timeout_ms":100,"selected":0}"#,
            "P0004: malformed frame: unknown field 'selected' in 'hello'",
        ),
        (
            E,
            r#"{"type":"hello","role":"engine","protocol":{"min":0,"max":0},"software":{"name":"m","version":"1"},"capabilities":[1],"timeout_ms":100}"#,
            "P0004: malformed frame: field 'capabilities[0]' in 'hello' has wrong type",
        ),
        (
            E,
            r#"{"type":"hello","role":"engine","protocol":{"min":0,"max":0},"software":{"name":"m","version":"1"},"capabilities":[],"timeout_ms":99}"#,
            "P0010: invalid value for 'timeout_ms' in 'hello': must be at least 100",
        ),
        (
            E,
            r#"{"type":"hello","role":"engine","protocol":{"min":2,"max":1},"software":{"name":"m","version":"1"},"capabilities":[],"timeout_ms":100}"#,
            "P0010: invalid value for 'protocol.min' in 'hello': must be at most 1",
        ),
        (
            E,
            r#"{"type":"hello","role":"endpoint","protocol":{"min":0,"max":0},"software":{"name":"m","version":"1"},"capabilities":[],"timeout_ms":100}"#,
            "P0010: invalid value for 'role' in 'hello': must equal 'engine'",
        ),
        (
            P,
            r#"{"type":"hello","role":"endpoint","protocol":{"min":0,"max":0},"selected":0,"software":{"name":"m","version":"1"},"capabilities":[],"targets":[{"id":"A","name":"a","resolution_ps":1,"pins":[{"name":"x","modes":["out"]}]}]}"#,
            "P0010: invalid value for 'targets[0].id' in 'hello': must be 1 to 64 bytes of 'a' to 'z', '0' to '9' and '_'",
        ),
        (
            P,
            r#"{"type":"hello","role":"endpoint","protocol":{"min":0,"max":0},"selected":0,"software":{"name":"m","version":"1"},"capabilities":[],"targets":[{"id":"a","name":"a","resolution_ps":1,"pins":[{"name":"x","modes":["dac"]}]}]}"#,
            "P0010: invalid value for 'targets[0].pins[0].modes[0]' in 'hello': must be 'out', 'in' or 'adc'",
        ),
        (
            E,
            r#"{"type":"pinmap","target":"s","pins":[{"pin":"a","node":"n","mode":"in"}]}"#,
            "P0004: malformed frame: missing field 'pins[0].v_il' in 'pinmap'",
        ),
        (
            E,
            r#"{"type":"pinmap","target":"s","pins":[{"pin":"a","node":"n","mode":"out","v_il":1}]}"#,
            "P0004: malformed frame: unknown field 'pins[0].v_il' in 'pinmap'",
        ),
        (
            P,
            r#"{"type":"pwm","t":0,"channel":"c","pin":"a","period_ps":10,"high_ps":11,"polarity":"high"}"#,
            "P0010: invalid value for 'high_ps' in 'pwm': must be at most 10",
        ),
        (
            P,
            r#"{"type":"pwm","t":0,"channel":"c","pin":"a","pin_n":"a","period_ps":10,"high_ps":1,"polarity":"high"}"#,
            "P0010: invalid value for 'pin_n' in 'pwm': must differ from 'pin'",
        ),
        (
            P,
            r#"{"type":"pulses","t":0,"channel":"c","pin":"a","items":[[1]],"idle":0}"#,
            "P0004: malformed frame: field 'items[0]' in 'pulses' has wrong type",
        ),
        (
            P,
            r#"{"type":"pulses","t":0,"channel":"c","pin":"a","items":[[1,0]],"idle":0}"#,
            "P0010: invalid value for 'items[0][1]' in 'pulses': must be at least 1",
        ),
        (
            P,
            r#"{"type":"uart","t":0,"pin":"a","baud":9600,"format":"7N1","data":[1]}"#,
            "P0010: invalid value for 'format' in 'uart': must be '8N1', '8E1', '8O1' or '8N2'",
        ),
        (
            P,
            r#"{"type":"uart","t":0,"pin":"a","baud":9600,"format":"8N1","data":[256]}"#,
            "P0010: invalid value for 'data[0]' in 'uart': must be at most 255",
        ),
        (
            P,
            r#"{"type":"checkpoint","id":3}"#,
            "P0004: malformed frame: missing field 'at' in 'checkpoint'",
        ),
        (
            E,
            r#"{"type":"checkpoint","id":3,"at":5}"#,
            "P0004: malformed frame: unknown field 'at' in 'checkpoint'",
        ),
        (
            E,
            r#"{"type":"bye","reason":"done","code":"P0001"}"#,
            "P0004: malformed frame: unknown field 'code' in 'bye'",
        ),
        (
            E,
            r#"{"type":"bye","reason":"error","code":"P0001"}"#,
            "P0004: malformed frame: missing field 'text' in 'bye'",
        ),
        (
            E,
            r#"{"type":"bye","reason":"error","code":"E0001","text":"x"}"#,
            "P0010: invalid value for 'code' in 'bye': must be a code P0001 to P0013",
        ),
        (
            E,
            r#"{"type":"bye","reason":"stop"}"#,
            "P0010: invalid value for 'reason' in 'bye': must be 'done' or 'error'",
        ),
        (
            P,
            r#"{"type":"stopped","at":5,"reason":"tired"}"#,
            "P0010: invalid value for 'reason' in 'stopped': must be 'event' or 'horizon'",
        ),
    ];
    for (sender, json, expected) in cases {
        let error = decode_json(*sender, json).expect_err(json);
        assert_eq!(&error.to_string(), expected, "{json}");
    }
}

#[test]
fn decode_rejects_cbor_details() {
    let advance = to_cbor(&Message::Advance { until: 5 }.to_item());
    let mut trailing = advance.clone();
    trailing.push(0);
    let mut tagged = vec![0xa2, 0x64];
    tagged.extend(b"type");
    tagged.extend([0x67]);
    tagged.extend(b"advance");
    tagged.extend([0x65]);
    tagged.extend(b"until");
    tagged.extend([0xc1, 0x05]); // tag 1 (epoch time) on the value
    let cases: Vec<(Vec<u8>, &str)> = vec![
        (trailing, "not valid CBOR"),
        (vec![0xbf, 0xff], "not valid CBOR"), // indefinite-length map
        (vec![0x82, 0x01], "not valid CBOR"), // array of 2 with 1 element
        (vec![0x83, 0x01, 0x02, 0x03], "not a map"),
        (tagged, "CBOR tag not allowed"),
        (vec![0xa1, 0x01, 0x02], "not valid CBOR"), // integer key
        (vec![0xa1, 0x61, 0xff, 0x01], "not valid CBOR"), // key not UTF-8
        (
            vec![0x9b, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff],
            "not valid CBOR",
        ),
    ];
    for (payload, detail) in cases {
        let error = decode(&payload, Encoding::Cbor, E).expect_err(detail);
        assert_eq!(
            error.text,
            format!("malformed frame: {detail}"),
            "{payload:02x?}"
        );
        assert_eq!(error.code, Code::P0004);
    }
    assert_eq!(
        decode(&advance, Encoding::Cbor, E).unwrap(),
        Message::Advance { until: 5 }
    );
}

/// emu#011: CBOR float16 and float32 (the encoder writes only float64, so
/// round trips never reach them) and duplicate CBOR map keys.
#[test]
fn cbor_short_floats_and_duplicate_keys() {
    let float = |bytes: &[u8]| match from_cbor(bytes).unwrap() {
        Item::Float(value) => value,
        other => panic!("{bytes:02x?}: {other:?}"),
    };
    assert_eq!(float(&[0xf9, 0x3c, 0x00]), 1.0);
    assert_eq!(float(&[0xf9, 0xc0, 0x00]), -2.0);
    assert_eq!(float(&[0xf9, 0x00, 0x01]), 2f64.powi(-24)); // smallest subnormal
    assert_eq!(float(&[0xf9, 0x7c, 0x00]), f64::INFINITY);
    assert_eq!(float(&[0xf9, 0xfc, 0x00]), f64::NEG_INFINITY);
    assert!(float(&[0xf9, 0x7e, 0x00]).is_nan());
    assert_eq!(float(&[0xfa, 0x3f, 0x80, 0x00, 0x00]), 1.0);
    assert_eq!(float(&[0xfa, 0x00, 0x00, 0x00, 0x01]), 2f64.powi(-149));
    assert_eq!(float(&[0xfa, 0xff, 0x80, 0x00, 0x00]), f64::NEG_INFINITY);
    assert!(float(&[0xfa, 0x7f, 0xc0, 0x00, 0x00]).is_nan());
    // Short or missing float bytes.
    assert!(from_cbor(&[0xf9, 0x3c]).is_err());
    assert!(from_cbor(&[0xfa, 0x3f, 0x80, 0x00]).is_err());
    // {"a": 1, "a": 2}: duplicate key, also through `decode`.
    assert!(from_cbor(&[0xa2, 0x61, b'a', 0x01, 0x61, b'a', 0x02]).is_err());
    let mut duplicate = vec![0xa2, 0x64];
    duplicate.extend(b"type");
    duplicate.push(0x63);
    duplicate.extend(b"bye");
    duplicate.push(0x64);
    duplicate.extend(b"type");
    duplicate.push(0x63);
    duplicate.extend(b"bye");
    let error = decode(&duplicate, Encoding::Cbor, E).expect_err("duplicate key");
    assert_eq!(error.text, "malformed frame: not valid CBOR");
}

/// emu#011: a JSON line of exactly the maximum followed by `\r` waits for
/// the `\n` (the `\r` alone is not over the limit); one byte more fails.
#[test]
fn json_line_of_maximum_length_with_crlf_split() {
    let mut line = b"{\"type\":\"bye\",\"reason\":\"done\"}".to_vec();
    line.resize(MAX_FRAME, b' ');
    let mut buffer = FrameBuffer::new(Encoding::Json);
    buffer.push(&line);
    buffer.push(b"\r");
    assert_eq!(buffer.next_frame().unwrap(), None);
    buffer.push(b"\n");
    let payload = buffer.next_frame().unwrap().unwrap();
    assert_eq!(payload.len(), MAX_FRAME);
    assert_eq!(
        decode(&payload, Encoding::Json, E).unwrap(),
        Message::Bye(ByeReason::Done)
    );
    let mut buffer = FrameBuffer::new(Encoding::Json);
    buffer.push(&line);
    buffer.push(b"\rx");
    assert_eq!(
        buffer.next_frame().unwrap_err().to_string(),
        "P0005: frame exceeds the maximum of 1048576 bytes"
    );
}

#[test]
fn decode_rejects_keeps_frame_buffer_usable() {
    for encoding in [Encoding::Json, Encoding::Cbor] {
        let good = encode(&Message::Advance { until: 7 }, encoding);
        let bad = match encoding {
            Encoding::Json => b"{\"type\":\"jump\"}\n".to_vec(),
            Encoding::Cbor => {
                let mut frame = vec![0, 0, 0, 2];
                frame.extend([0xbf, 0xff]);
                frame
            }
        };
        let mut buffer = FrameBuffer::new(encoding);
        let mut all = bad.clone();
        all.extend(&good);
        all.extend(&good);
        buffer.push(&all);
        let first = buffer.next_frame().unwrap().unwrap();
        assert!(decode(&first, encoding, E).is_err());
        for _ in 0..2 {
            let next = buffer.next_frame().unwrap().unwrap();
            assert_eq!(
                decode(&next, encoding, E).unwrap(),
                Message::Advance { until: 7 }
            );
        }
        assert!(!buffer.partial());
        assert_eq!(buffer.next_frame().unwrap(), None);
    }
}

#[test]
fn framing_split_joined_and_limits() {
    for encoding in [Encoding::Json, Encoding::Cbor] {
        let frame = encode(&Message::Advance { until: 99 }, encoding);
        // One byte per read.
        let mut buffer = FrameBuffer::new(encoding);
        for (index, byte) in frame.iter().enumerate() {
            assert_eq!(buffer.next_frame().unwrap(), None);
            buffer.push(&[*byte]);
            assert!(buffer.partial(), "byte {index}");
        }
        let payload = buffer.next_frame().unwrap().unwrap();
        assert_eq!(
            decode(&payload, encoding, E).unwrap(),
            Message::Advance { until: 99 }
        );
    }
    // CBOR length 0 and one byte over the maximum (header 00 10 00 01).
    let mut buffer = FrameBuffer::new(Encoding::Cbor);
    buffer.push(&[0, 0, 0, 0]);
    assert_eq!(
        buffer.next_frame().unwrap_err().to_string(),
        "P0004: malformed frame: length 0"
    );
    let mut buffer = FrameBuffer::new(Encoding::Cbor);
    buffer.push(&[0x00, 0x10, 0x00, 0x01]);
    assert_eq!(
        buffer.next_frame().unwrap_err().to_string(),
        "P0005: frame exceeds the maximum of 1048576 bytes"
    );
    // Maximum CBOR payload is accepted as a frame.
    let mut buffer = FrameBuffer::new(Encoding::Cbor);
    buffer.push(&[0x00, 0x10, 0x00, 0x00]);
    buffer.push(&vec![0u8; MAX_FRAME]);
    assert_eq!(buffer.next_frame().unwrap().unwrap().len(), MAX_FRAME);
    // JSON: empty line, CRLF, line of exactly the maximum, one byte more.
    let mut buffer = FrameBuffer::new(Encoding::Json);
    buffer.push(b"\n");
    assert_eq!(
        buffer.next_frame().unwrap_err().to_string(),
        "P0004: malformed frame: empty line"
    );
    let mut buffer = FrameBuffer::new(Encoding::Json);
    buffer.push(b"{\"type\":\"advance\",\"until\":3}\r\n");
    assert_eq!(
        buffer.next_frame().unwrap().unwrap(),
        b"{\"type\":\"advance\",\"until\":3}"
    );
    let mut line = b"{\"type\":\"bye\",\"reason\":\"done\"}".to_vec();
    line.resize(MAX_FRAME, b' ');
    let mut buffer = FrameBuffer::new(Encoding::Json);
    buffer.push(&line);
    assert_eq!(buffer.next_frame().unwrap(), None);
    buffer.push(b"\n");
    let payload = buffer.next_frame().unwrap().unwrap();
    assert_eq!(
        decode(&payload, Encoding::Json, E).unwrap(),
        Message::Bye(ByeReason::Done)
    );
    let mut buffer = FrameBuffer::new(Encoding::Json);
    line.push(b' ');
    buffer.push(&line);
    assert_eq!(
        buffer.next_frame().unwrap_err().to_string(),
        "P0005: frame exceeds the maximum of 1048576 bytes"
    );
}

// ------------------------------------------------------------ sessions

/// Endpoint for `scripted` on a free loopback port, served in a thread.
fn start(encoding: Encoding) -> (String, thread::JoinHandle<SessionEnd>) {
    start_with(encoding, Endpoint::for_target("scripted").unwrap())
}

fn start_with(
    encoding: Encoding,
    mut endpoint: Endpoint,
) -> (String, thread::JoinHandle<SessionEnd>) {
    let listener = Listener::bind(&ListenSpec::parse("tcp:127.0.0.1:0").unwrap()).unwrap();
    let spec = listener.spec().to_string();
    let handle = thread::spawn(move || session::serve(&listener, encoding, &mut endpoint).unwrap());
    (spec, handle)
}

fn sent(text: &str) -> SessionEnd {
    let (code, text) = text.split_once(": ").unwrap();
    SessionEnd::Sent(ProtocolError {
        code: Code::parse(code).unwrap(),
        text: text.to_string(),
    })
}

fn edge(t: u64, pin: &str, level: u8) -> Message {
    Message::Edge {
        t,
        pin: pin.to_string(),
        level,
    }
}

fn stopped_event(at: u64) -> Message {
    Message::Stopped {
        at,
        reason: mspice_emu_bridge::protocol::StopReason::Event,
    }
}

#[test]
fn demo_sequence_early_stops_and_horizon() {
    for encoding in [Encoding::Json, Encoding::Cbor] {
        let (spec, handle) = start(encoding);
        let mut client = Client::connect(&spec, encoding);
        let hello = client.hello();
        assert_eq!(hello.software.0, "mspice-emu");
        // Test-Change TC-028-1: the scripted target offers `power` (emu#028 R1).
        assert_eq!(hello.capabilities, ["power"]);
        client.pinmap("scripted", &["LED", "TX"]);
        assert_eq!(
            client.advance(3_000_000).unwrap(),
            [edge(1_000_000, "LED", 1), stopped_event(1_000_000)]
        );
        assert_eq!(
            client.advance(3_000_000).unwrap(),
            [edge(1_500_000, "TX", 1), stopped_event(1_500_000)]
        );
        assert_eq!(
            client.advance(3_000_000).unwrap(),
            [
                edge(2_000_000, "LED", 0),
                edge(2_000_000, "TX", 0),
                stopped_event(2_000_000)
            ]
        );
        assert_eq!(
            client.advance(3_000_000).unwrap(),
            [Message::Stopped {
                at: 3_000_000,
                reason: mspice_emu_bridge::protocol::StopReason::Horizon
            }]
        );
        assert_eq!(client.accepted_time(), 3_000_000);
        client.bye();
        assert!(client.closes_within(STEP));
        assert_eq!(handle.join().unwrap(), SessionEnd::Done);
    }
}

#[test]
fn unmapped_pins_are_not_reported() {
    let (spec, handle) = start(Encoding::Json);
    let mut client = Client::connect(&spec, Encoding::Json);
    client.hello();
    client.pinmap("scripted", &["TX"]);
    assert_eq!(
        client.advance(3_000_000).unwrap(),
        [edge(1_500_000, "TX", 1), stopped_event(1_500_000)]
    );
    assert_eq!(
        client.advance(3_000_000).unwrap(),
        [edge(2_000_000, "TX", 0), stopped_event(2_000_000)]
    );
    client.bye();
    assert_eq!(handle.join().unwrap(), SessionEnd::Done);
}

/// Runs `steps` after the handshake (and `pinmap` if `map`), sends `bad` and
/// expects `bye` with `expected` and the endpoint to close.
fn expect_bye_after(map: bool, steps: &[&str], bad: &str, expected: &str) {
    let (spec, handle) = start(Encoding::Json);
    let mut client = Client::connect(&spec, Encoding::Json);
    client.hello();
    if map {
        client.pinmap("scripted", &["LED", "TX"]);
    }
    for step in steps {
        client.send_raw(format!("{step}\n").as_bytes());
    }
    for step in steps {
        if step.contains("\"advance\"") {
            // Drain the replies of earlier steps.
            while !matches!(client.recv(STEP), Got::Message(Message::Stopped { .. })) {}
        }
    }
    client.send_raw(format!("{bad}\n").as_bytes());
    let (code, text) = client.expect_error(STEP);
    assert_eq!(format!("{code}: {text}"), expected, "{bad}");
    assert!(client.closes_within(Duration::from_secs(2)), "{bad}");
    assert_eq!(handle.join().unwrap(), sent(expected), "{bad}");
}

#[test]
fn errors_have_exact_text() {
    // Wrong version: both ranges in the text.
    let (spec, handle) = start(Encoding::Json);
    let mut client = Client::connect(&spec, Encoding::Json);
    client.send(&Client::engine_hello((1, 2), &[]));
    let (code, text) = client.expect_error(STEP);
    assert_eq!(
        format!("{code}: {text}"),
        "P0001: no common protocol version: engine supports 1..2, endpoint supports 0..0"
    );
    assert!(client.closes_within(Duration::from_secs(2)));
    assert_eq!(
        handle.join().unwrap(),
        sent("P0001: no common protocol version: engine supports 1..2, endpoint supports 0..0")
    );

    let pinmap = |target: &str, pin: &str, mode: &str| {
        format!(
            r#"{{"type":"pinmap","target":"{target}","pins":[{{"pin":"{pin}","node":"n","mode":"{mode}"}}]}}"#
        )
    };
    // Section 9.2 order: target, pin names, modes.
    expect_bye_after(
        false,
        &[],
        &pinmap("esp32s3", "PB9", "dac"),
        "P0012: unknown target 'esp32s3'",
    );
    expect_bye_after(
        false,
        &[],
        &pinmap("scripted", "PB9", "dac"),
        "P0002: unknown pin 'PB9' for target 'scripted'",
    );
    expect_bye_after(
        false,
        &[],
        &pinmap("scripted", "LED", "dac"),
        "P0010: invalid value for 'pins[0].mode' in 'pinmap': must be 'out', 'in' or 'adc'",
    );
    expect_bye_after(
        false,
        &[],
        &pinmap("scripted", "LED", "adc"),
        "P0010: invalid value for 'pins[0].mode' in 'pinmap': mode 'adc' not offered by pin 'LED'",
    );
    expect_bye_after(
        false,
        &[],
        r#"{"type":"pinmap","target":"scripted","pins":[{"pin":"LED","node":"a","mode":"out"},{"pin":"LED","node":"b","mode":"out"}]}"#,
        "P0010: invalid value for 'pins[1].pin' in 'pinmap': pin 'LED' is mapped twice",
    );
    expect_bye_after(
        false,
        &[],
        r#"{"type":"pinmap","target":"scripted","pins":[]}"#,
        "P0010: invalid value for 'pins' in 'pinmap': must have 1 to 1024 entries",
    );
    // States, capabilities, values.
    expect_bye_after(
        false,
        &[],
        r#"{"type":"advance","until":1000}"#,
        "P0008: unexpected message 'advance' in state 'ready'",
    );
    expect_bye_after(
        true,
        &[],
        r#"{"type":"hello","role":"engine","protocol":{"min":0,"max":0},"software":{"name":"m","version":"1"},"capabilities":[],"timeout_ms":100}"#,
        "P0008: unexpected message 'hello' in state 'idle'",
    );
    expect_bye_after(
        true,
        &[],
        r#"{"type":"stopped","at":5,"reason":"horizon"}"#,
        "P0008: unexpected message 'stopped' in state 'idle'",
    );
    expect_bye_after(
        true,
        &[],
        r#"{"type":"checkpoint","id":1}"#,
        "P0009: message 'checkpoint' needs capability 'checkpoint', which was not agreed",
    );
    expect_bye_after(
        true,
        &[],
        r#"{"type":"restore","id":9}"#,
        "P0009: message 'restore' needs capability 'checkpoint', which was not agreed",
    );
    expect_bye_after(
        true,
        &[],
        r#"{"type":"uart","t":0,"pin":"LED","baud":9600,"format":"8N1","data":[1]}"#,
        "P0009: message 'uart' needs capability 'uart', which was not agreed",
    );
    expect_bye_after(
        true,
        &[],
        r#"{"type":"edge","t":0,"pin":"PB9","level":1}"#,
        "P0002: unknown pin 'PB9' for target 'scripted'",
    );
    expect_bye_after(
        true,
        &[],
        r#"{"type":"edge","t":0,"pin":"LED","level":1}"#,
        "P0010: invalid value for 'pin' in 'edge': pin 'LED' is mapped as 'out'",
    );
    expect_bye_after(
        true,
        &[],
        r#"{"type":"advance","until":0}"#,
        "P0010: invalid value for 'until' in 'advance': must be greater than 0",
    );
    expect_bye_after(
        true,
        &[r#"{"type":"advance","until":3000000}"#],
        r#"{"type":"advance","until":1000000}"#,
        "P0010: invalid value for 'until' in 'advance': must be greater than 1000000",
    );
    expect_bye_after(
        true,
        &[],
        r#"{"type":"edge","t":0,"pin":"LED"}"#,
        "P0004: malformed frame: missing field 'level' in 'edge'",
    );
    expect_bye_after(
        true,
        &[],
        "not json",
        "P0004: malformed frame: not valid JSON",
    );
    expect_bye_after(true, &[], "", "P0004: malformed frame: empty line");
}

#[test]
fn errors_frame_of_max_size_accepted() {
    let (spec, handle) = start(Encoding::Json);
    let mut client = Client::connect(&spec, Encoding::Json);
    client.hello();
    let mut line = b"{\"type\":\"bye\",\"reason\":\"done\"}".to_vec();
    line.resize(MAX_FRAME, b' ');
    line.push(b'\n');
    client.send_raw(&line);
    assert!(client.closes_within(STEP));
    assert_eq!(handle.join().unwrap(), SessionEnd::Done);
}

#[test]
fn oversized_frames_are_refused() {
    // JSON: 1 048 577 bytes without '\n'.
    let (spec, handle) = start(Encoding::Json);
    let mut client = Client::connect(&spec, Encoding::Json);
    client.hello();
    client.send_raw(&vec![b' '; MAX_FRAME + 1]);
    let (code, text) = client.expect_error(STEP);
    assert_eq!(
        format!("{code}: {text}"),
        "P0005: frame exceeds the maximum of 1048576 bytes"
    );
    assert_eq!(
        handle.join().unwrap(),
        sent("P0005: frame exceeds the maximum of 1048576 bytes")
    );
    // CBOR: header 00 10 00 01, no payload sent.
    let (spec, handle) = start(Encoding::Cbor);
    let mut client = Client::connect(&spec, Encoding::Cbor);
    client.hello();
    client.send_raw(&[0x00, 0x10, 0x00, 0x01]);
    let (code, text) = client.expect_error(STEP);
    assert_eq!(
        format!("{code}: {text}"),
        "P0005: frame exceeds the maximum of 1048576 bytes"
    );
    assert!(client.closes_within(Duration::from_secs(2)));
    assert_eq!(
        handle.join().unwrap(),
        sent("P0005: frame exceeds the maximum of 1048576 bytes")
    );
}

#[test]
fn truncated_frame_times_out() {
    let (spec, handle) = start(Encoding::Cbor);
    let mut client = Client::connect(&spec, Encoding::Cbor);
    client.hello();
    let started = Instant::now();
    client.send_raw(&[0, 0, 0, 100, 0xa1, 0x64]);
    let (code, text) = client.expect_error(STEP);
    let elapsed = started.elapsed();
    assert_eq!(
        format!("{code}: {text}"),
        "P0006: timeout: no complete frame within 1000 ms"
    );
    assert!(
        elapsed >= Duration::from_millis(950) && elapsed < Duration::from_millis(2000),
        "{elapsed:?}"
    );
    assert_eq!(
        handle.join().unwrap(),
        sent("P0006: timeout: no complete frame within 1000 ms")
    );
}

#[test]
fn silent_client_times_out() {
    let (spec, handle) = start(Encoding::Json);
    let started = Instant::now();
    let mut client = Client::connect(&spec, Encoding::Json);
    let (code, text) = client.expect_error(STEP);
    let elapsed = started.elapsed();
    assert_eq!(
        format!("{code}: {text}"),
        "P0006: timeout: no hello within 5000 ms"
    );
    assert!(
        elapsed >= Duration::from_millis(4950) && elapsed < Duration::from_millis(6000),
        "{elapsed:?}"
    );
    // The endpoint closes at the latest T_BYE after its bye.
    assert!(client.closes_within(Duration::from_millis(1500)));
    assert_eq!(
        handle.join().unwrap(),
        sent("P0006: timeout: no hello within 5000 ms")
    );
}

#[test]
fn second_client_is_refused() {
    let (spec, handle) = start(Encoding::Json);
    let mut first = Client::connect(&spec, Encoding::Json);
    first.hello();
    let mut second = Client::connect(&spec, Encoding::Json);
    let (code, text) = second.expect_error(STEP);
    assert_eq!(
        format!("{code}: {text}"),
        "P0013: only one client at a time"
    );
    assert!(second.closes_within(STEP));
    // The first connection is not affected.
    first.pinmap("scripted", &["LED"]);
    assert_eq!(
        first.advance(1_200_000).unwrap()[0],
        edge(1_000_000, "LED", 1)
    );
    first.bye();
    assert_eq!(handle.join().unwrap(), SessionEnd::Done);
}

#[test]
fn engine_bye_with_error_and_lost_connection() {
    let (spec, handle) = start(Encoding::Json);
    let mut client = Client::connect(&spec, Encoding::Json);
    client.hello();
    client.send(&Message::Bye(ByeReason::Error {
        code: "P0006".to_string(),
        text: "timeout: no reply to 'advance' within 10000 ms".to_string(),
    }));
    assert!(client.closes_within(STEP));
    assert_eq!(
        handle.join().unwrap(),
        SessionEnd::PeerError {
            code: "P0006".to_string(),
            text: "timeout: no reply to 'advance' within 10000 ms".to_string()
        }
    );
    // Client drops the connection during advance.
    let (spec, handle) = start(Encoding::Json);
    let mut client = Client::connect(&spec, Encoding::Json);
    client.hello();
    client.pinmap("scripted", &["LED"]);
    client.send(&Message::Advance { until: 3_000_000 });
    drop(client);
    assert_eq!(handle.join().unwrap(), SessionEnd::Lost);
}

// ------------------------------------------------- endpoint rules, no I/O

fn engine_hello() -> Message {
    Client::engine_hello((0, 0), &["uart"])
}

fn mapped_endpoint() -> Endpoint {
    let mut endpoint = Endpoint::for_target("scripted").unwrap();
    endpoint.handle(engine_hello()).unwrap();
    endpoint
        .handle(
            decode_json(
                E,
                r#"{"type":"pinmap","target":"scripted","pins":[{"pin":"LED","node":"a","mode":"out"}]}"#,
            )
            .unwrap(),
        )
        .unwrap();
    endpoint
}

#[test]
fn advance_below_accepted_time_changes_nothing() {
    let mut endpoint = mapped_endpoint();
    endpoint
        .handle(Message::Advance { until: 1_200_000 })
        .unwrap();
    assert_eq!(endpoint.accepted_time(), 1_000_000);
    let error = endpoint
        .handle(Message::Advance { until: 900_000 })
        .unwrap_err();
    assert_eq!(
        error,
        Failure::Protocol(ProtocolError {
            code: Code::P0010,
            text: "invalid value for 'until' in 'advance': must be greater than 1000000"
                .to_string()
        })
    );
    assert_eq!(endpoint.accepted_time(), 1_000_000);
    assert_eq!(endpoint.state(), State::Idle);
    // The next valid advance works (the session layer closes on any error;
    // this shows the state is unchanged).
    let (replies, _) = endpoint
        .handle(Message::Advance { until: 1_200_000 })
        .unwrap();
    assert_eq!(
        replies,
        [Message::Stopped {
            at: 1_200_000,
            reason: mspice_emu_bridge::protocol::StopReason::Horizon
        }]
    );
    assert_eq!(endpoint.accepted_time(), 1_200_000);
}

/// Target with an input pin, for the input rules of section 7.
fn input_endpoint() -> Endpoint {
    let script = Script::parse("pin OUT\npin BTN\nat 1000 OUT high\n").unwrap();
    let info = TargetInfo {
        id: "bench".to_string(),
        name: "Bench".to_string(),
        resolution_ps: 1,
        pins: vec![
            PinInfo {
                name: "OUT".to_string(),
                modes: vec![Mode::Out],
            },
            PinInfo {
                name: "BTN".to_string(),
                modes: vec![Mode::In],
            },
        ],
    };
    let mut endpoint = Endpoint::new(
        info,
        Box::new(ScriptedMcu::new(script)),
        vec!["uart".to_string()],
    )
    .unwrap();
    endpoint.handle(engine_hello()).unwrap();
    assert_eq!(endpoint.agreed_capabilities(), ["uart"]);
    endpoint
        .handle(
            decode_json(
                E,
                r#"{"type":"pinmap","target":"bench","pins":[{"pin":"OUT","node":"a","mode":"out"},{"pin":"BTN","node":"b","mode":"in","v_il":0.8,"v_ih":2}]}"#,
            )
            .unwrap(),
        )
        .unwrap();
    endpoint
}

fn protocol_error(
    result: Result<(Vec<Message>, mspice_emu_bridge::protocol::Outcome), Failure>,
) -> String {
    match result {
        Err(Failure::Protocol(error)) => error.to_string(),
        other => panic!("expected protocol error, got {other:?}"),
    }
}

#[test]
fn inputs_follow_the_time_rules() {
    let mut endpoint = input_endpoint();
    endpoint.handle(edge(500, "BTN", 1)).unwrap();
    // Pending input after the next horizon: P0007 when advance arrives.
    endpoint.handle(edge(5000, "BTN", 0)).unwrap();
    assert_eq!(
        protocol_error(endpoint.handle(Message::Advance { until: 4000 })),
        "P0007: time 5000 ps is after the end of the granted horizon 4000 ps"
    );
    assert_eq!(endpoint.accepted_time(), 0);

    let mut endpoint = input_endpoint();
    let (replies, _) = endpoint.handle(Message::Advance { until: 4000 }).unwrap();
    assert_eq!(replies, [edge(1000, "OUT", 1), stopped_event(1000)]);
    assert_eq!(
        protocol_error(endpoint.handle(edge(999, "BTN", 1))),
        "P0003: time 999 ps is before the start of the granted horizon 1000 ps"
    );
    endpoint.handle(edge(1000, "BTN", 1)).unwrap();
    let uart = decode_json(
        E,
        r#"{"type":"uart","t":1500,"pin":"BTN","baud":9600,"format":"8N1","data":[65]}"#,
    )
    .unwrap();
    endpoint.handle(uart).unwrap();
    assert_eq!(
        protocol_error(endpoint.handle(edge(2000, "OUT", 1))),
        "P0010: invalid value for 'pin' in 'edge': pin 'OUT' is mapped as 'out'"
    );
    let value = decode_json(
        E,
        r#"{"type":"value","id":1,"t":1,"pin":"BTN","volts":1.0}"#,
    )
    .unwrap();
    assert_eq!(
        protocol_error(endpoint.handle(value)),
        "P0008: unexpected message 'value' in state 'idle'"
    );
    let (replies, _) = endpoint.handle(Message::Advance { until: 4000 }).unwrap();
    assert_eq!(
        replies,
        [Message::Stopped {
            at: 4000,
            reason: mspice_emu_bridge::protocol::StopReason::Horizon
        }]
    );
}

#[test]
fn thresholds_are_checked_after_target_and_pins() {
    let mut endpoint = Endpoint::new(
        TargetInfo {
            id: "bench".to_string(),
            name: "Bench".to_string(),
            resolution_ps: 1,
            pins: vec![PinInfo {
                name: "BTN".to_string(),
                modes: vec![Mode::In],
            }],
        },
        Box::new(ScriptedMcu::new(Script::parse("pin BTN\n").unwrap())),
        Vec::new(),
    )
    .unwrap();
    endpoint.handle(engine_hello()).unwrap();
    let bad = decode_json(E, r#"{"type":"pinmap","target":"bench","pins":[{"pin":"BTN","node":"b","mode":"in","v_il":2,"v_ih":2}]}"#).unwrap();
    assert_eq!(
        protocol_error(endpoint.handle(bad)),
        "P0010: invalid value for 'pins[0].v_il' in 'pinmap': must be less than v_ih 2.0"
    );
    assert_eq!(endpoint.state(), State::Ready);
}

// ------------------------------------------------- test client rule checks

/// A fake endpoint that sends `script` after the client's `advance`.
fn fake_endpoint(script: Vec<Message>) -> String {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut reader = std::io::BufReader::new(stream.try_clone().unwrap());
        let mut writer = stream;
        let mut line = String::new();
        // Wait for advance.
        while std::io::BufRead::read_line(&mut reader, &mut line).unwrap() > 0 {
            if line.contains("\"advance\"") {
                break;
            }
            line.clear();
        }
        for message in script {
            std::io::Write::write_all(&mut writer, &encode(&message, Encoding::Json)).unwrap();
        }
        thread::sleep(Duration::from_millis(500));
    });
    format!("tcp:{addr}")
}

#[test]
fn client_checks_rules_itself() {
    let cases: Vec<(Vec<Message>, &str)> = vec![
        (
            vec![edge(10, "A", 1), stopped_event(10), edge(10, "A", 0)],
            "rule: message 'edge' after 'stopped' in state 'idle'",
        ),
        (
            vec![edge(150, "A", 1), stopped_event(150)],
            "rule P0007: 'edge' at 150 ps after until 100 ps",
        ),
        (
            vec![edge(10, "A", 1), edge(20, "A", 0), stopped_event(20)],
            "rule: early stop: 'edge' at 20 ps after first event time 10 ps",
        ),
        (
            vec![edge(10, "B", 1), stopped_event(10)],
            "rule: 'edge' on pin 'B' not mapped as 'out'",
        ),
        (
            vec![
                edge(10, "A", 1),
                Message::Stopped {
                    at: 100,
                    reason: mspice_emu_bridge::protocol::StopReason::Horizon,
                },
            ],
            "rule: 'stopped' at 100 ps reason Horizon with first event Some(10), until 100",
        ),
    ];
    for (script, expected) in cases {
        let spec = fake_endpoint(script);
        let mut client = Client::connect(&spec, Encoding::Json);
        client.pinmap("fake", &["A"]);
        assert_eq!(client.advance(100).unwrap_err(), expected);
    }
}

fn bench_info() -> TargetInfo {
    TargetInfo {
        id: "bench".to_string(),
        name: "Bench".to_string(),
        resolution_ps: 1,
        pins: vec![PinInfo {
            name: "BTN".to_string(),
            modes: vec![Mode::In],
        }],
    }
}

fn bench_endpoint(capabilities: &[&str]) -> Result<Endpoint, mspice_emu_bridge::Error> {
    Endpoint::new(
        bench_info(),
        Box::new(ScriptedMcu::new(Script::parse("pin BTN\n").unwrap())),
        capabilities.iter().map(ToString::to_string).collect(),
    )
}

// emu#016, decision 2026-12-11-016 (variant A): `checkpoint` is rejected
// while no adapter implements it.
#[test]
fn new_rejects_the_checkpoint_capability() {
    for capabilities in [
        &["checkpoint"][..],
        &["sample", "uart", "checkpoint", "pwm"],
    ] {
        let error = bench_endpoint(capabilities).unwrap_err();
        assert_eq!(error.code(), "EMU029");
        assert_eq!(
            error.to_string(),
            "capability 'checkpoint' is offered but the endpoint does not implement it"
        );
    }
    assert_eq!(mspice_emu_bridge::protocol::NOT_IMPLEMENTED, ["checkpoint"]);
}

#[test]
fn new_accepts_implemented_capabilities() {
    for capabilities in [&[][..], &["pwm", "sample", "uart"]] {
        let mut endpoint = bench_endpoint(capabilities).unwrap();
        let (replies, _) = endpoint
            .handle(Client::engine_hello(
                (0, 0),
                &["pwm", "pulses", "sample", "uart", "checkpoint"],
            ))
            .unwrap();
        match &replies[..] {
            [Message::Hello(hello)] => assert_eq!(hello.capabilities, capabilities),
            other => panic!("expected hello, got {other:?}"),
        }
        assert_eq!(endpoint.agreed_capabilities(), capabilities);
    }
}

// Engine offers `checkpoint`, the endpoint does not: unchanged P0009 in
// `idle`, never P0008.
#[test]
fn checkpoint_offered_only_by_the_engine_gives_p0009() {
    for adapter_capabilities in [
        mspice_emu_bridge::Adapter::capabilities(&ScriptedMcu::new(
            Script::parse("pin BTN\n").unwrap(),
        )),
        vec!["sample".to_string(), "uart".to_string()],
    ] {
        let caps: Vec<&str> = adapter_capabilities.iter().map(String::as_str).collect();
        let mut endpoint = bench_endpoint(&caps).unwrap();
        endpoint
            .handle(Client::engine_hello((0, 0), &["uart", "checkpoint"]))
            .unwrap();
        assert!(
            !endpoint
                .agreed_capabilities()
                .contains(&"checkpoint".to_string())
        );
        endpoint
            .handle(
                decode_json(
                    E,
                    r#"{"type":"pinmap","target":"bench","pins":[{"pin":"BTN","node":"b","mode":"in","v_il":0.8,"v_ih":2}]}"#,
                )
                .unwrap(),
            )
            .unwrap();
        assert_eq!(endpoint.state(), State::Idle);
        for (message, name) in [
            (r#"{"type":"checkpoint","id":1}"#, "checkpoint"),
            (r#"{"type":"restore","id":1}"#, "restore"),
        ] {
            assert_eq!(
                protocol_error(endpoint.handle(decode_json(E, message).unwrap())),
                format!(
                    "P0009: message '{name}' needs capability 'checkpoint', which was not agreed"
                )
            );
            assert_eq!(endpoint.state(), State::Idle);
        }
    }
}
