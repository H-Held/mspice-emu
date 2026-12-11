// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! The 14 messages of DRAFT.md section 9 and their checks without context.
//!
//! Order of checks inside one message: unknown fields (wire order), missing
//! fields, wrong types (table order), then value limits (`P0010`). Nested
//! field names: `protocol.min`, `targets[0].pins[1].modes`.
//!
//! Checks that need the session (state, `t_acc`, pin map, capabilities, the
//! `pinmap` order of section 9.2) live in the endpoint and the test client.

use super::error::ProtocolError;
use super::item::Item;

/// Largest time in ps (2^63 - 1).
pub const MAX_TIME: u64 = i64::MAX as u64;

/// Sender of a message. Decides direction-dependent fields.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Engine,
    Endpoint,
}

impl Role {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Engine => "engine",
            Self::Endpoint => "endpoint",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Out,
    In,
    Adc,
}

impl Mode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Out => "out",
            Self::In => "in",
            Self::Adc => "adc",
        }
    }

    fn parse(text: &str) -> Option<Self> {
        match text {
            "out" => Some(Self::Out),
            "in" => Some(Self::In),
            "adc" => Some(Self::Adc),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Hello {
    pub role: Role,
    /// `(min, max)`.
    pub protocol: (u64, u64),
    /// `(name, version)`.
    pub software: (String, String),
    pub capabilities: Vec<String>,
    /// Engine only.
    pub timeout_ms: Option<u64>,
    /// Endpoint only.
    pub selected: Option<u64>,
    /// Endpoint only.
    pub targets: Option<Vec<TargetInfo>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TargetInfo {
    pub id: String,
    pub name: String,
    pub resolution_ps: u64,
    pub pins: Vec<PinInfo>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PinInfo {
    pub name: String,
    /// Mode names as sent. Unknown names fail the decode.
    pub modes: Vec<Mode>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pinmap {
    pub target: String,
    pub pins: Vec<PinMapping>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PinMapping {
    pub pin: String,
    pub node: String,
    /// Mode name as sent; checked by the endpoint (draft order 9.2).
    pub mode: String,
    /// `(v_il, v_ih)`, present exactly for mode `in`.
    pub thresholds: Option<(f64, f64)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StopReason {
    Event,
    Horizon,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Polarity {
    High,
    Low,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pwm {
    pub t: u64,
    pub channel: String,
    pub pin: String,
    pub pin_n: Option<String>,
    pub period_ps: u64,
    pub high_ps: u64,
    pub dead_ps: Option<u64>,
    pub polarity: Polarity,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Uart {
    pub t: u64,
    pub pin: String,
    pub baud: u64,
    pub format: String,
    pub data: Vec<u8>,
}

/// `power` (DRAFT.md 9.14, emu#028).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Power {
    pub t: u64,
    pub domain: String,
    pub state: String,
    pub clock_hz: Option<u64>,
    pub detail: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ByeReason {
    Done,
    Error { code: String, text: String },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Message {
    Hello(Hello),
    Pinmap(Pinmap),
    Advance {
        until: u64,
    },
    Stopped {
        at: u64,
        reason: StopReason,
    },
    Edge {
        t: u64,
        pin: String,
        level: u8,
    },
    Pwm(Pwm),
    Pulses {
        t: u64,
        channel: String,
        pin: String,
        items: Vec<(u8, u64)>,
        idle: u8,
    },
    Sample {
        id: u64,
        t: u64,
        pin: String,
    },
    Value {
        id: u64,
        t: u64,
        pin: String,
        volts: f64,
    },
    Uart(Uart),
    /// `at`: reply only.
    Checkpoint {
        id: u64,
        at: Option<u64>,
    },
    /// `at`: reply only.
    Restore {
        id: u64,
        at: Option<u64>,
    },
    Bye(ByeReason),
    Power(Power),
}

pub const MESSAGE_TYPES: [&str; 14] = [
    "hello",
    "pinmap",
    "advance",
    "stopped",
    "edge",
    "pwm",
    "pulses",
    "sample",
    "value",
    "uart",
    "checkpoint",
    "restore",
    "bye",
    "power",
];

impl Message {
    pub const fn type_name(&self) -> &'static str {
        match self {
            Self::Hello(_) => "hello",
            Self::Pinmap(_) => "pinmap",
            Self::Advance { .. } => "advance",
            Self::Stopped { .. } => "stopped",
            Self::Edge { .. } => "edge",
            Self::Pwm(_) => "pwm",
            Self::Pulses { .. } => "pulses",
            Self::Sample { .. } => "sample",
            Self::Value { .. } => "value",
            Self::Uart(_) => "uart",
            Self::Checkpoint { .. } => "checkpoint",
            Self::Restore { .. } => "restore",
            Self::Bye(_) => "bye",
            Self::Power(_) => "power",
        }
    }

    /// Capability a message needs (DRAFT.md section 5), if any.
    pub const fn capability(&self) -> Option<&'static str> {
        match self {
            Self::Pwm(_) => Some("pwm"),
            Self::Pulses { .. } => Some("pulses"),
            Self::Sample { .. } | Self::Value { .. } => Some("sample"),
            Self::Uart(_) => Some("uart"),
            Self::Checkpoint { .. } | Self::Restore { .. } => Some("checkpoint"),
            Self::Power(_) => Some("power"),
            _ => None,
        }
    }

    /// Error `bye` for a protocol error.
    pub fn bye_error(error: &ProtocolError) -> Self {
        Self::Bye(ByeReason::Error {
            code: error.code.to_string(),
            text: error.text.clone(),
        })
    }

    /// Decodes one message sent by `sender`.
    pub fn from_item(item: &Item, sender: Role) -> Result<Self, ProtocolError> {
        let Item::Map(map) = item else {
            return Err(ProtocolError::malformed("not a map"));
        };
        let message_type = match map.iter().find(|(key, _)| key == "type") {
            None => return Err(ProtocolError::malformed("missing field 'type'")),
            Some((_, Item::Text(text))) => text.as_str(),
            Some(_) => {
                return Err(ProtocolError::malformed("field 'type' has wrong type"));
            }
        };
        let Some(name) = MESSAGE_TYPES
            .iter()
            .find(|candidate| **candidate == message_type)
        else {
            return Err(ProtocolError::malformed(format!(
                "unknown message type '{message_type}'"
            )));
        };
        let obj = Obj {
            message: name,
            path: String::new(),
            map,
        };
        match *name {
            "hello" => decode_hello(&obj, sender),
            "pinmap" => decode_pinmap(&obj),
            "advance" => {
                obj.keys(&["until"], &["until"])?;
                let until = obj.uint("until")?;
                obj.time("until", until)?;
                Ok(Self::Advance { until })
            }
            "stopped" => {
                obj.keys(&["at", "reason"], &["at", "reason"])?;
                let at = obj.uint("at")?;
                let reason = obj.text("reason")?;
                obj.time("at", at)?;
                let reason = match reason.as_str() {
                    "event" => StopReason::Event,
                    "horizon" => StopReason::Horizon,
                    _ => return Err(obj.invalid("reason", "must be 'event' or 'horizon'")),
                };
                Ok(Self::Stopped { at, reason })
            }
            "edge" => {
                obj.keys(&["t", "pin", "level"], &["t", "pin", "level"])?;
                let t = obj.uint("t")?;
                let pin = obj.text("pin")?;
                let level = obj.uint("level")?;
                obj.time("t", t)?;
                obj.short_text("pin", &pin)?;
                Ok(Self::Edge {
                    t,
                    pin,
                    level: obj.bit("level", level)?,
                })
            }
            "pwm" => decode_pwm(&obj),
            "pulses" => decode_pulses(&obj),
            "sample" => {
                obj.keys(&["id", "t", "pin"], &["id", "t", "pin"])?;
                let id = obj.uint("id")?;
                let t = obj.uint("t")?;
                let pin = obj.text("pin")?;
                obj.max("id", id, u64::from(u32::MAX))?;
                obj.time("t", t)?;
                obj.short_text("pin", &pin)?;
                Ok(Self::Sample { id, t, pin })
            }
            "value" => {
                let fields = ["id", "t", "pin", "volts"];
                obj.keys(&fields, &fields)?;
                let id = obj.uint("id")?;
                let t = obj.uint("t")?;
                let pin = obj.text("pin")?;
                let volts = obj.float("volts")?;
                obj.max("id", id, u64::from(u32::MAX))?;
                obj.time("t", t)?;
                obj.short_text("pin", &pin)?;
                obj.finite("volts", volts)?;
                Ok(Self::Value { id, t, pin, volts })
            }
            "uart" => decode_uart(&obj),
            "power" => decode_power(&obj),
            "checkpoint" | "restore" => {
                // `at`: required in the reply (endpoint), not allowed in the
                // request (engine).
                if sender == Role::Engine {
                    obj.keys(&["id"], &["id"])?;
                } else {
                    obj.keys(&["id", "at"], &["id", "at"])?;
                }
                let id = obj.uint("id")?;
                let at = obj.get("at").map(|_| obj.uint("at")).transpose()?;
                obj.max("id", id, u64::from(u32::MAX))?;
                if let Some(at) = at {
                    obj.time("at", at)?;
                }
                Ok(if *name == "checkpoint" {
                    Self::Checkpoint { id, at }
                } else {
                    Self::Restore { id, at }
                })
            }
            _ => decode_bye(&obj),
        }
    }

    /// Item in table order of DRAFT.md section 9.
    pub fn to_item(&self) -> Item {
        let mut map = Map::new(self.type_name());
        match self {
            Self::Hello(hello) => {
                map.text("role", hello.role.as_str());
                map.put(
                    "protocol",
                    Item::Map(vec![
                        ("min".to_string(), uint(hello.protocol.0)),
                        ("max".to_string(), uint(hello.protocol.1)),
                    ]),
                );
                map.put(
                    "software",
                    Item::Map(vec![
                        ("name".to_string(), Item::Text(hello.software.0.clone())),
                        ("version".to_string(), Item::Text(hello.software.1.clone())),
                    ]),
                );
                map.put(
                    "capabilities",
                    Item::List(
                        hello
                            .capabilities
                            .iter()
                            .map(|cap| Item::Text(cap.clone()))
                            .collect(),
                    ),
                );
                if let Some(timeout) = hello.timeout_ms {
                    map.uint("timeout_ms", timeout);
                }
                if let Some(selected) = hello.selected {
                    map.uint("selected", selected);
                }
                if let Some(targets) = &hello.targets {
                    map.put(
                        "targets",
                        Item::List(targets.iter().map(target_item).collect()),
                    );
                }
            }
            Self::Pinmap(pinmap) => {
                map.text("target", &pinmap.target);
                map.put(
                    "pins",
                    Item::List(pinmap.pins.iter().map(mapping_item).collect()),
                );
            }
            Self::Advance { until } => map.uint("until", *until),
            Self::Stopped { at, reason } => {
                map.uint("at", *at);
                map.text(
                    "reason",
                    match reason {
                        StopReason::Event => "event",
                        StopReason::Horizon => "horizon",
                    },
                );
            }
            Self::Edge { t, pin, level } => {
                map.uint("t", *t);
                map.text("pin", pin);
                map.uint("level", u64::from(*level));
            }
            Self::Pwm(pwm) => {
                map.uint("t", pwm.t);
                map.text("channel", &pwm.channel);
                map.text("pin", &pwm.pin);
                if let Some(pin_n) = &pwm.pin_n {
                    map.text("pin_n", pin_n);
                }
                map.uint("period_ps", pwm.period_ps);
                map.uint("high_ps", pwm.high_ps);
                if let Some(dead) = pwm.dead_ps {
                    map.uint("dead_ps", dead);
                }
                map.text(
                    "polarity",
                    match pwm.polarity {
                        Polarity::High => "high",
                        Polarity::Low => "low",
                    },
                );
            }
            Self::Pulses {
                t,
                channel,
                pin,
                items,
                idle,
            } => {
                map.uint("t", *t);
                map.text("channel", channel);
                map.text("pin", pin);
                map.put(
                    "items",
                    Item::List(
                        items
                            .iter()
                            .map(|(level, duration)| {
                                Item::List(vec![uint(u64::from(*level)), uint(*duration)])
                            })
                            .collect(),
                    ),
                );
                map.uint("idle", u64::from(*idle));
            }
            Self::Sample { id, t, pin } => {
                map.uint("id", *id);
                map.uint("t", *t);
                map.text("pin", pin);
            }
            Self::Value { id, t, pin, volts } => {
                map.uint("id", *id);
                map.uint("t", *t);
                map.text("pin", pin);
                map.put("volts", Item::Float(*volts));
            }
            Self::Uart(uart) => {
                map.uint("t", uart.t);
                map.text("pin", &uart.pin);
                map.uint("baud", uart.baud);
                map.text("format", &uart.format);
                map.put(
                    "data",
                    Item::List(
                        uart.data
                            .iter()
                            .map(|byte| uint(u64::from(*byte)))
                            .collect(),
                    ),
                );
            }
            Self::Checkpoint { id, at } | Self::Restore { id, at } => {
                map.uint("id", *id);
                if let Some(at) = at {
                    map.uint("at", *at);
                }
            }
            Self::Power(power) => {
                map.uint("t", power.t);
                map.text("domain", &power.domain);
                map.text("state", &power.state);
                if let Some(clock) = power.clock_hz {
                    map.uint("clock_hz", clock);
                }
                if let Some(detail) = &power.detail {
                    map.text("detail", detail);
                }
            }
            Self::Bye(reason) => match reason {
                ByeReason::Done => map.text("reason", "done"),
                ByeReason::Error { code, text } => {
                    map.text("reason", "error");
                    map.text("code", code);
                    map.text("text", text);
                }
            },
        }
        Item::Map(map.0)
    }
}

fn uint(value: u64) -> Item {
    Item::Int(i128::from(value))
}

struct Map(Vec<(String, Item)>);

impl Map {
    fn new(message_type: &str) -> Self {
        Self(vec![(
            "type".to_string(),
            Item::Text(message_type.to_string()),
        )])
    }

    fn put(&mut self, key: &str, value: Item) {
        self.0.push((key.to_string(), value));
    }

    fn text(&mut self, key: &str, value: &str) {
        self.put(key, Item::Text(value.to_string()));
    }

    fn uint(&mut self, key: &str, value: u64) {
        self.put(key, uint(value));
    }
}

fn target_item(target: &TargetInfo) -> Item {
    Item::Map(vec![
        ("id".to_string(), Item::Text(target.id.clone())),
        ("name".to_string(), Item::Text(target.name.clone())),
        ("resolution_ps".to_string(), uint(target.resolution_ps)),
        (
            "pins".to_string(),
            Item::List(
                target
                    .pins
                    .iter()
                    .map(|pin| {
                        Item::Map(vec![
                            ("name".to_string(), Item::Text(pin.name.clone())),
                            (
                                "modes".to_string(),
                                Item::List(
                                    pin.modes
                                        .iter()
                                        .map(|mode| Item::Text(mode.as_str().to_string()))
                                        .collect(),
                                ),
                            ),
                        ])
                    })
                    .collect(),
            ),
        ),
    ])
}

fn mapping_item(mapping: &PinMapping) -> Item {
    let mut map = vec![
        ("pin".to_string(), Item::Text(mapping.pin.clone())),
        ("node".to_string(), Item::Text(mapping.node.clone())),
        ("mode".to_string(), Item::Text(mapping.mode.clone())),
    ];
    if let Some((v_il, v_ih)) = mapping.thresholds {
        map.push(("v_il".to_string(), Item::Float(v_il)));
        map.push(("v_ih".to_string(), Item::Float(v_ih)));
    }
    Item::Map(map)
}

// ------------------------------------------------------------ decoding

/// One map being decoded, with its path for error texts.
struct Obj<'a> {
    message: &'static str,
    path: String,
    map: &'a [(String, Item)],
}

impl<'a> Obj<'a> {
    fn nested(&self, path: String, item: &'a Item) -> Result<Self, ProtocolError> {
        match item {
            Item::Map(map) => Ok(Obj {
                message: self.message,
                path,
                map,
            }),
            _ => Err(self.wrong_type_path(&path)),
        }
    }

    fn field(&self, key: &str) -> String {
        if self.path.is_empty() {
            key.to_string()
        } else {
            format!("{}.{key}", self.path)
        }
    }

    fn get(&self, key: &str) -> Option<&'a Item> {
        self.map
            .iter()
            .find(|(candidate, _)| candidate == key)
            .map(|(_, item)| item)
    }

    /// Unknown fields (wire order), then missing ones (`required` order).
    /// `type` is allowed at the top level only.
    fn keys(&self, allowed: &[&str], required: &[&str]) -> Result<(), ProtocolError> {
        for (key, _) in self.map {
            let top_type = self.path.is_empty() && key == "type";
            if !top_type && !allowed.contains(&key.as_str()) {
                return Err(self.unknown_field(key));
            }
        }
        for key in required {
            self.require(key)?;
        }
        Ok(())
    }

    fn unknown_field(&self, key: &str) -> ProtocolError {
        ProtocolError::malformed(format!(
            "unknown field '{}' in '{}'",
            self.field(key),
            self.message
        ))
    }

    fn require(&self, key: &str) -> Result<&'a Item, ProtocolError> {
        self.get(key).ok_or_else(|| {
            ProtocolError::malformed(format!(
                "missing field '{}' in '{}'",
                self.field(key),
                self.message
            ))
        })
    }

    fn not_allowed(&self, key: &str) -> Result<(), ProtocolError> {
        match self.get(key) {
            Some(_) => Err(self.unknown_field(key)),
            None => Ok(()),
        }
    }

    fn wrong_type_path(&self, path: &str) -> ProtocolError {
        ProtocolError::malformed(format!(
            "field '{path}' in '{}' has wrong type",
            self.message
        ))
    }

    fn wrong_type(&self, key: &str) -> ProtocolError {
        self.wrong_type_path(&self.field(key))
    }

    fn uint(&self, key: &str) -> Result<u64, ProtocolError> {
        uint_at(self, &self.field(key), self.require(key)?)
    }

    fn float(&self, key: &str) -> Result<f64, ProtocolError> {
        match self.require(key)? {
            Item::Float(value) => Ok(*value),
            // Integer form accepted (DRAFT.md section 4).
            #[allow(clippy::cast_precision_loss)]
            Item::Int(value) => Ok(*value as f64),
            _ => Err(self.wrong_type(key)),
        }
    }

    fn text(&self, key: &str) -> Result<String, ProtocolError> {
        match self.require(key)? {
            Item::Text(text) => Ok(text.clone()),
            _ => Err(self.wrong_type(key)),
        }
    }

    fn list(&self, key: &str) -> Result<&'a [Item], ProtocolError> {
        match self.require(key)? {
            Item::List(list) => Ok(list),
            _ => Err(self.wrong_type(key)),
        }
    }

    fn texts(&self, key: &str) -> Result<Vec<String>, ProtocolError> {
        self.list(key)?
            .iter()
            .enumerate()
            .map(|(index, item)| match item {
                Item::Text(text) => Ok(text.clone()),
                _ => Err(self.wrong_type_path(&format!("{}[{index}]", self.field(key)))),
            })
            .collect()
    }

    fn invalid(&self, key: &str, reason: impl std::fmt::Display) -> ProtocolError {
        ProtocolError::invalid(&self.field(key), self.message, reason)
    }

    fn max(&self, key: &str, value: u64, limit: u64) -> Result<(), ProtocolError> {
        if value > limit {
            Err(self.invalid(key, format!("must be at most {limit}")))
        } else {
            Ok(())
        }
    }

    fn min(&self, key: &str, value: u64, limit: u64) -> Result<(), ProtocolError> {
        if value < limit {
            Err(self.invalid(key, format!("must be at least {limit}")))
        } else {
            Ok(())
        }
    }

    fn time(&self, key: &str, value: u64) -> Result<(), ProtocolError> {
        self.max(key, value, MAX_TIME)
    }

    fn bit(&self, key: &str, value: u64) -> Result<u8, ProtocolError> {
        match value {
            0 => Ok(0),
            1 => Ok(1),
            _ => Err(self.invalid(key, "must be 0 or 1")),
        }
    }

    fn finite(&self, key: &str, value: f64) -> Result<(), ProtocolError> {
        if value.is_finite() {
            Ok(())
        } else {
            Err(self.invalid(key, "must be finite"))
        }
    }

    fn text_len(&self, key: &str, text: &str, min: usize, max: usize) -> Result<(), ProtocolError> {
        if text.len() < min {
            Err(self.invalid(key, format!("must be at least {min} bytes")))
        } else if text.len() > max {
            Err(self.invalid(key, format!("must be at most {max} bytes")))
        } else {
            Ok(())
        }
    }

    fn short_text(&self, key: &str, text: &str) -> Result<(), ProtocolError> {
        self.text_len(key, text, 0, 256)
    }

    fn entries(
        &self,
        key: &str,
        count: usize,
        min: usize,
        max: usize,
    ) -> Result<(), ProtocolError> {
        if count < min || count > max {
            Err(self.invalid(key, format!("must have {min} to {max} entries")))
        } else {
            Ok(())
        }
    }
}

fn uint_at(obj: &Obj<'_>, path: &str, item: &Item) -> Result<u64, ProtocolError> {
    match item {
        Item::Int(value) if *value >= 0 => u64::try_from(*value).map_err(|_| {
            ProtocolError::invalid(path, obj.message, format!("must be at most {}", u64::MAX))
        }),
        _ => Err(obj.wrong_type_path(path)),
    }
}

fn decode_hello(obj: &Obj<'_>, sender: Role) -> Result<Message, ProtocolError> {
    let all = [
        "role",
        "protocol",
        "software",
        "capabilities",
        "timeout_ms",
        "selected",
        "targets",
    ];
    obj.keys(&all, &["role", "protocol", "software", "capabilities"])?;
    match sender {
        Role::Engine => {
            obj.require("timeout_ms")?;
            obj.not_allowed("selected")?;
            obj.not_allowed("targets")?;
        }
        Role::Endpoint => {
            obj.not_allowed("timeout_ms")?;
            obj.require("selected")?;
            obj.require("targets")?;
        }
    }
    let role = obj.text("role")?;
    let protocol = obj.nested("protocol".to_string(), obj.require("protocol")?)?;
    protocol.keys(&["min", "max"], &["min", "max"])?;
    let min = protocol.uint("min")?;
    let max = protocol.uint("max")?;
    let software = obj.nested("software".to_string(), obj.require("software")?)?;
    software.keys(&["name", "version"], &["name", "version"])?;
    let name = software.text("name")?;
    let version = software.text("version")?;
    let capabilities = obj.texts("capabilities")?;
    let timeout_ms = obj
        .get("timeout_ms")
        .map(|_| obj.uint("timeout_ms"))
        .transpose()?;
    let selected = obj
        .get("selected")
        .map(|_| obj.uint("selected"))
        .transpose()?;
    let targets = match obj.get("targets") {
        Some(_) => Some(decode_targets(obj)?),
        None => None,
    };

    if role != sender.as_str() {
        return Err(obj.invalid("role", format!("must equal '{}'", sender.as_str())));
    }
    if min > max {
        return Err(protocol.invalid("min", format!("must be at most {max}")));
    }
    software.short_text("name", &name)?;
    software.short_text("version", &version)?;
    obj.entries("capabilities", capabilities.len(), 0, 32)?;
    for (index, cap) in capabilities.iter().enumerate() {
        obj.short_text(&format!("capabilities[{index}]"), cap)?;
    }
    if let Some(timeout) = timeout_ms {
        obj.min("timeout_ms", timeout, 100)?;
        obj.max("timeout_ms", timeout, 3_600_000)?;
    }
    if let Some(selected) = selected
        && (selected < min || selected > max)
    {
        return Err(obj.invalid("selected", format!("must be in {min}..{max}")));
    }
    let targets = match targets {
        Some(targets) => {
            check_targets(obj, &targets)?;
            Some(
                targets
                    .into_iter()
                    .map(|(mut target, modes)| {
                        for (pin, names) in target.pins.iter_mut().zip(modes) {
                            pin.modes = names.iter().filter_map(|name| Mode::parse(name)).collect();
                        }
                        target
                    })
                    .collect(),
            )
        }
        None => None,
    };
    Ok(Message::Hello(Hello {
        role: sender,
        protocol: (min, max),
        software: (name, version),
        capabilities,
        timeout_ms,
        selected,
        targets,
    }))
}

/// Target with mode names still unchecked: `(target, mode names per pin)`.
type RawTarget = (TargetInfo, Vec<Vec<String>>);

fn decode_targets(obj: &Obj<'_>) -> Result<Vec<RawTarget>, ProtocolError> {
    obj.list("targets")?
        .iter()
        .enumerate()
        .map(|(index, item)| {
            let target = obj.nested(format!("targets[{index}]"), item)?;
            let fields = ["id", "name", "resolution_ps", "pins"];
            target.keys(&fields, &fields)?;
            let id = target.text("id")?;
            let name = target.text("name")?;
            let resolution_ps = target.uint("resolution_ps")?;
            let mut pins = Vec::new();
            let mut modes = Vec::new();
            for (pin_index, pin_item) in target.list("pins")?.iter().enumerate() {
                let pin = target.nested(target.field(&format!("pins[{pin_index}]")), pin_item)?;
                pin.keys(&["name", "modes"], &["name", "modes"])?;
                pins.push(PinInfo {
                    name: pin.text("name")?,
                    modes: Vec::new(),
                });
                modes.push(pin.texts("modes")?);
            }
            Ok((
                TargetInfo {
                    id,
                    name,
                    resolution_ps,
                    pins,
                },
                modes,
            ))
        })
        .collect()
}

fn check_targets(obj: &Obj<'_>, targets: &[RawTarget]) -> Result<(), ProtocolError> {
    obj.entries("targets", targets.len(), 1, 256)?;
    for (index, (target, modes)) in targets.iter().enumerate() {
        let prefix = format!("targets[{index}]");
        let id_ok = (1..=64).contains(&target.id.len())
            && target
                .id
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_');
        if !id_ok {
            return Err(obj.invalid(
                &format!("{prefix}.id"),
                "must be 1 to 64 bytes of 'a' to 'z', '0' to '9' and '_'",
            ));
        }
        obj.short_text(&format!("{prefix}.name"), &target.name)?;
        obj.min(&format!("{prefix}.resolution_ps"), target.resolution_ps, 1)?;
        obj.entries(&format!("{prefix}.pins"), target.pins.len(), 1, 1024)?;
        for (pin_index, (pin, pin_modes)) in target.pins.iter().zip(modes).enumerate() {
            obj.short_text(&format!("{prefix}.pins[{pin_index}].name"), &pin.name)?;
            for (mode_index, mode) in pin_modes.iter().enumerate() {
                if Mode::parse(mode).is_none() {
                    return Err(obj.invalid(
                        &format!("{prefix}.pins[{pin_index}].modes[{mode_index}]"),
                        "must be 'out', 'in' or 'adc'",
                    ));
                }
            }
        }
    }
    Ok(())
}

fn decode_pinmap(obj: &Obj<'_>) -> Result<Message, ProtocolError> {
    obj.keys(&["target", "pins"], &["target", "pins"])?;
    let target = obj.text("target")?;
    let mut pins = Vec::new();
    for (index, item) in obj.list("pins")?.iter().enumerate() {
        let entry = obj.nested(format!("pins[{index}]"), item)?;
        entry.keys(
            &["pin", "node", "mode", "v_il", "v_ih"],
            &["pin", "node", "mode"],
        )?;
        let pin = entry.text("pin")?;
        let node = entry.text("node")?;
        let mode = entry.text("mode")?;
        let thresholds = match mode.as_str() {
            "in" => {
                entry.require("v_il")?;
                entry.require("v_ih")?;
                Some((entry.float("v_il")?, entry.float("v_ih")?))
            }
            "out" | "adc" => {
                entry.not_allowed("v_il")?;
                entry.not_allowed("v_ih")?;
                None
            }
            // Invalid mode: P0010 from the endpoint, after target and pins.
            _ => match (entry.get("v_il"), entry.get("v_ih")) {
                (Some(_), Some(_)) => Some((entry.float("v_il")?, entry.float("v_ih")?)),
                _ => None,
            },
        };
        pins.push(PinMapping {
            pin,
            node,
            mode,
            thresholds,
        });
    }
    Ok(Message::Pinmap(Pinmap { target, pins }))
}

impl Pinmap {
    /// Value checks of section 9.2 in the draft's order: target (`P0012`),
    /// pin names (`P0002`), then counts, modes and thresholds (`P0010`).
    pub fn check<'t>(&self, targets: &'t [TargetInfo]) -> Result<&'t TargetInfo, ProtocolError> {
        self.check_with(targets, &|_| None)
    }

    /// [`Pinmap::check`]; `output_refused(pin)`: the reason why `pin`
    /// cannot be `out` (input-only pin, emu#021), reported as
    /// `invalid value for 'pin' in 'pinmap': <reason>` where the mode is
    /// checked.
    pub fn check_with<'t>(
        &self,
        targets: &'t [TargetInfo],
        output_refused: &dyn Fn(&str) -> Option<String>,
    ) -> Result<&'t TargetInfo, ProtocolError> {
        let target = targets
            .iter()
            .find(|target| target.id == self.target)
            .ok_or_else(|| ProtocolError::unknown_target(&self.target))?;
        for mapping in &self.pins {
            if !target.pins.iter().any(|pin| pin.name == mapping.pin) {
                return Err(ProtocolError::unknown_pin(&mapping.pin, &self.target));
            }
        }
        let invalid =
            |field: String, reason: String| ProtocolError::invalid(&field, "pinmap", reason);
        if self.pins.is_empty() || self.pins.len() > 1024 {
            return Err(invalid(
                "pins".to_string(),
                "must have 1 to 1024 entries".to_string(),
            ));
        }
        for (index, mapping) in self.pins.iter().enumerate() {
            if self.pins[..index]
                .iter()
                .any(|other| other.pin == mapping.pin)
            {
                return Err(invalid(
                    format!("pins[{index}].pin"),
                    format!("pin '{}' is mapped twice", mapping.pin),
                ));
            }
            if mapping.node.len() > 256 {
                return Err(invalid(
                    format!("pins[{index}].node"),
                    "must be at most 256 bytes".to_string(),
                ));
            }
            let Some(mode) = Mode::parse(&mapping.mode) else {
                return Err(invalid(
                    format!("pins[{index}].mode"),
                    "must be 'out', 'in' or 'adc'".to_string(),
                ));
            };
            if mode == Mode::Out
                && let Some(reason) = output_refused(&mapping.pin)
            {
                return Err(invalid("pin".to_string(), reason));
            }
            let offered = target
                .pins
                .iter()
                .find(|pin| pin.name == mapping.pin)
                .is_some_and(|pin| pin.modes.contains(&mode));
            if !offered {
                return Err(invalid(
                    format!("pins[{index}].mode"),
                    format!(
                        "mode '{}' not offered by pin '{}'",
                        mode.as_str(),
                        mapping.pin
                    ),
                ));
            }
            if let Some((v_il, v_ih)) = mapping.thresholds {
                if !v_il.is_finite() {
                    return Err(invalid(
                        format!("pins[{index}].v_il"),
                        "must be finite".to_string(),
                    ));
                }
                if !v_ih.is_finite() {
                    return Err(invalid(
                        format!("pins[{index}].v_ih"),
                        "must be finite".to_string(),
                    ));
                }
                if v_il >= v_ih {
                    return Err(invalid(
                        format!("pins[{index}].v_il"),
                        format!("must be less than v_ih {v_ih:?}"),
                    ));
                }
            }
        }
        Ok(target)
    }
}

fn decode_pwm(obj: &Obj<'_>) -> Result<Message, ProtocolError> {
    obj.keys(
        &[
            "t",
            "channel",
            "pin",
            "pin_n",
            "period_ps",
            "high_ps",
            "dead_ps",
            "polarity",
        ],
        &["t", "channel", "pin", "period_ps", "high_ps", "polarity"],
    )?;
    let t = obj.uint("t")?;
    let channel = obj.text("channel")?;
    let pin = obj.text("pin")?;
    let pin_n = obj.get("pin_n").map(|_| obj.text("pin_n")).transpose()?;
    let period_ps = obj.uint("period_ps")?;
    let high_ps = obj.uint("high_ps")?;
    let dead_ps = obj
        .get("dead_ps")
        .map(|_| obj.uint("dead_ps"))
        .transpose()?;
    let polarity = obj.text("polarity")?;

    obj.time("t", t)?;
    obj.text_len("channel", &channel, 1, 64)?;
    obj.short_text("pin", &pin)?;
    if let Some(pin_n) = &pin_n {
        obj.short_text("pin_n", pin_n)?;
        if *pin_n == pin {
            return Err(obj.invalid("pin_n", "must differ from 'pin'"));
        }
    }
    obj.min("period_ps", period_ps, 1)?;
    obj.max("high_ps", high_ps, period_ps)?;
    if let Some(dead) = dead_ps {
        obj.max("dead_ps", dead, period_ps / 2)?;
    }
    let polarity = match polarity.as_str() {
        "high" => Polarity::High,
        "low" => Polarity::Low,
        _ => return Err(obj.invalid("polarity", "must be 'high' or 'low'")),
    };
    Ok(Message::Pwm(Pwm {
        t,
        channel,
        pin,
        pin_n,
        period_ps,
        high_ps,
        dead_ps,
        polarity,
    }))
}

fn decode_pulses(obj: &Obj<'_>) -> Result<Message, ProtocolError> {
    let fields = ["t", "channel", "pin", "items", "idle"];
    obj.keys(&fields, &fields)?;
    let t = obj.uint("t")?;
    let channel = obj.text("channel")?;
    let pin = obj.text("pin")?;
    let mut raw_items = Vec::new();
    for (index, item) in obj.list("items")?.iter().enumerate() {
        let path = format!("items[{index}]");
        match item {
            Item::List(pair) if pair.len() == 2 => raw_items.push((
                uint_at(obj, &format!("{path}[0]"), &pair[0])?,
                uint_at(obj, &format!("{path}[1]"), &pair[1])?,
            )),
            _ => return Err(obj.wrong_type_path(&path)),
        }
    }
    let idle = obj.uint("idle")?;

    obj.time("t", t)?;
    obj.text_len("channel", &channel, 1, 64)?;
    obj.short_text("pin", &pin)?;
    obj.entries("items", raw_items.len(), 1, 65_536)?;
    let mut items = Vec::with_capacity(raw_items.len());
    for (index, (level, duration)) in raw_items.into_iter().enumerate() {
        let level = obj.bit(&format!("items[{index}][0]"), level)?;
        obj.min(&format!("items[{index}][1]"), duration, 1)?;
        items.push((level, duration));
    }
    let idle = obj.bit("idle", idle)?;
    Ok(Message::Pulses {
        t,
        channel,
        pin,
        items,
        idle,
    })
}

fn decode_uart(obj: &Obj<'_>) -> Result<Message, ProtocolError> {
    let fields = ["t", "pin", "baud", "format", "data"];
    obj.keys(&fields, &fields)?;
    let t = obj.uint("t")?;
    let pin = obj.text("pin")?;
    let baud = obj.uint("baud")?;
    let format = obj.text("format")?;
    let data = obj
        .list("data")?
        .iter()
        .enumerate()
        .map(|(index, item)| uint_at(obj, &format!("data[{index}]"), item))
        .collect::<Result<Vec<_>, _>>()?;

    obj.time("t", t)?;
    obj.short_text("pin", &pin)?;
    obj.min("baud", baud, 1)?;
    obj.max("baud", baud, 100_000_000)?;
    if !["8N1", "8E1", "8O1", "8N2"].contains(&format.as_str()) {
        return Err(obj.invalid("format", "must be '8N1', '8E1', '8O1' or '8N2'"));
    }
    obj.entries("data", data.len(), 1, 4096)?;
    let mut bytes = Vec::with_capacity(data.len());
    for (index, value) in data.into_iter().enumerate() {
        obj.max(&format!("data[{index}]"), value, 255)?;
        bytes.push(u8::try_from(value).unwrap_or(u8::MAX));
    }
    Ok(Message::Uart(Uart {
        t,
        pin,
        baud,
        format,
        data: bytes,
    }))
}

fn decode_power(obj: &Obj<'_>) -> Result<Message, ProtocolError> {
    obj.keys(
        &["t", "domain", "state", "clock_hz", "detail"],
        &["t", "domain", "state"],
    )?;
    let t = obj.uint("t")?;
    let domain = obj.text("domain")?;
    let state = obj.text("state")?;
    let clock_hz = obj
        .get("clock_hz")
        .map(|_| obj.uint("clock_hz"))
        .transpose()?;
    let detail = obj.get("detail").map(|_| obj.text("detail")).transpose()?;

    obj.time("t", t)?;
    for (key, text) in [("domain", &domain), ("state", &state)] {
        if text.is_empty() {
            return Err(obj.invalid(key, "must not be empty"));
        }
        if text.len() > 32 {
            return Err(obj.invalid(key, "must be at most 32 bytes"));
        }
    }
    if clock_hz == Some(0) {
        return Err(obj.invalid("clock_hz", "must be greater than 0"));
    }
    if let Some(detail) = &detail {
        obj.text_len("detail", detail, 0, 64)?;
    }
    Ok(Message::Power(Power {
        t,
        domain,
        state,
        clock_hz,
        detail,
    }))
}

fn decode_bye(obj: &Obj<'_>) -> Result<Message, ProtocolError> {
    obj.keys(&["reason", "code", "text"], &["reason"])?;
    let reason = obj.text("reason")?;
    match reason.as_str() {
        "done" => {
            obj.not_allowed("code")?;
            obj.not_allowed("text")?;
            Ok(Message::Bye(ByeReason::Done))
        }
        "error" => {
            obj.require("code")?;
            obj.require("text")?;
            let code = obj.text("code")?;
            let text = obj.text("text")?;
            if super::error::Code::parse(&code).is_none() {
                return Err(obj.invalid("code", "must be a code P0001 to P0013"));
            }
            obj.text_len("text", &text, 0, 1024)?;
            Ok(Message::Bye(ByeReason::Error { code, text }))
        }
        _ => {
            // Types first, then the value error.
            if obj.get("code").is_some() {
                obj.text("code")?;
            }
            if obj.get("text").is_some() {
                obj.text("text")?;
            }
            Err(obj.invalid("reason", "must be 'done' or 'error'"))
        }
    }
}
