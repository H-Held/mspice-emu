// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! `[radio]` section of the co-simulation file (TOML). Own reader for a
//! TOML subset, std only: one value per line; strings, numbers, booleans,
//! one-line arrays of numbers. Tables outside `radio` are skipped line by
//! line. Format: `docs/radio.md`.

use super::RadioError;
use super::physics::Channel;

pub const TX_POWER_MIN_DBM: f64 = -10.0;
pub const TX_POWER_MAX_DBM: f64 = 30.0;
/// Largest absolute coordinate in m (emu#034). Far beyond any 2.4 GHz
/// link; keeps every distance, path loss and RSSI a finite number.
pub const POSITION_LIMIT_M: f64 = 1_000_000.0;

/// Whole medium config. `Default`: no nodes, defaults of `docs/radio.md`.
#[derive(Clone, Debug, PartialEq)]
pub struct RadioConfig {
    /// Seed of the random frame loss.
    pub seed: u64,
    /// 2 = free space.
    pub path_loss_exponent: f64,
    /// Default receiver sensitivity; a node may override it.
    pub sensitivity_dbm: f64,
    /// Frames below this SINR fail.
    pub sinr_threshold_db: f64,
    pub noise_figure_db: f64,
    /// Random loss of otherwise good frames, 0 to 1.
    pub loss_rate: f64,
    pub nodes: Vec<Node>,
    pub walls: Vec<Wall>,
    pub interferers: Vec<Interferer>,
}

impl Default for RadioConfig {
    fn default() -> Self {
        Self {
            seed: 0,
            path_loss_exponent: 2.0,
            sensitivity_dbm: -90.0,
            sinr_threshold_db: 10.0,
            noise_figure_db: 6.0,
            loss_rate: 0.0,
            nodes: Vec::new(),
            walls: Vec::new(),
            interferers: Vec::new(),
        }
    }
}

/// One radio node. `id` is the endpoint name for emulated devices.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub id: String,
    /// x, y, z in m.
    pub position: [f64; 3],
    pub tx_power_dbm: f64,
    pub antenna_gain_dbi: f64,
    /// `None`: `RadioConfig::sensitivity_dbm`.
    pub sensitivity_dbm: Option<f64>,
}

impl Node {
    /// Node with 20 dBm, 0 dBi and the default sensitivity.
    pub fn new(id: &str, position: [f64; 3]) -> Self {
        Self {
            id: id.to_string(),
            position,
            tx_power_dbm: 20.0,
            antenna_gain_dbi: 0.0,
            sensitivity_dbm: None,
        }
    }
}

/// Wall as a line segment in x/y over the full height.
#[derive(Clone, Debug, PartialEq)]
pub struct Wall {
    pub from: [f64; 2],
    pub to: [f64; 2],
    pub loss_db: f64,
}

/// External noise source.
#[derive(Clone, Debug, PartialEq)]
pub struct Interferer {
    pub position: [f64; 3],
    /// EIRP in dBm.
    pub power_dbm: f64,
    pub kind: InterfererKind,
}

#[derive(Clone, Debug, PartialEq)]
pub enum InterfererKind {
    /// Wi-Fi router: on for `duty` of every `period_ps`, from t = 0.
    Router {
        channel: Channel,
        duty: f64,
        period_ps: u64,
    },
    /// Microwave oven: on in the first half of every mains period; the
    /// narrow carrier sweeps linearly from `sweep_mhz.0` to `sweep_mhz.1`
    /// during the on time.
    Microwave {
        mains_hz: u64,
        sweep_mhz: (f64, f64),
    },
}

/// Host network behind a simulated access point (emu#025).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostBridge {
    /// No host network: DHCP and ping of the access point only.
    None,
    /// User-mode NAT: TCP and UDP to host sockets.
    Nat,
    /// TAP device: not supported; `EMU070` at start, radio part runs.
    Tap,
}

/// Simulated access point `[[radio.ap]]` (emu#025): a radio node that
/// answers scans, lets stations join (open or WPA2-PSK) and runs DHCP.
#[derive(Clone, Debug, PartialEq)]
pub struct AccessPoint {
    /// Radio node id; default `ap<k>` (k from 1, file order).
    pub id: String,
    /// 1 to 32 bytes.
    pub ssid: String,
    /// Passphrase, 8 to 63 printable ASCII characters; empty: open network.
    pub psk: String,
    pub channel: Channel,
    /// x, y, z in m.
    pub position: [f64; 3],
    pub tx_power_dbm: f64,
    pub antenna_gain_dbi: f64,
    /// `None`: `RadioConfig::sensitivity_dbm`.
    pub sensitivity_dbm: Option<f64>,
    pub bridge: HostBridge,
    /// IPv4 address of the access point in its /24 network; DHCP hands out
    /// the addresses 100 to 199 of it.
    pub address: [u8; 4],
}

impl AccessPoint {
    /// Open access point on `channel` at the origin, 20 dBm, 192.168.4.1,
    /// no host bridge.
    pub fn new(id: &str, ssid: &str, channel: Channel) -> Self {
        Self {
            id: id.to_string(),
            ssid: ssid.to_string(),
            psk: String::new(),
            channel,
            position: [0.0; 3],
            tx_power_dbm: 20.0,
            antenna_gain_dbi: 0.0,
            sensitivity_dbm: None,
            bridge: HostBridge::None,
            address: [192, 168, 4, 1],
        }
    }

    /// The radio node of this access point.
    pub fn node(&self) -> Node {
        Node {
            id: self.id.clone(),
            position: self.position,
            tx_power_dbm: self.tx_power_dbm,
            antenna_gain_dbi: self.antenna_gain_dbi,
            sensitivity_dbm: self.sensitivity_dbm,
        }
    }

    /// Reads every `[[radio.ap]]` of a co-simulation file (file order).
    /// Errors: `EMU064` with the line, `EMU061` channel, `EMU063` tx power.
    pub fn parse(text: &str) -> Result<Vec<Self>, RadioError> {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let Some(tables) = read_tables(text)? else {
            return Ok(Vec::new());
        };
        let mut aps = Vec::new();
        for (index, table) in tables.aps.into_iter().enumerate() {
            aps.push(access_point(Reader::new(table), index + 1)?);
        }
        Ok(aps)
    }

    /// Checks values and ranges; `reason` without line.
    pub fn validate(&self) -> Result<(), RadioError> {
        let config = |reason: String| RadioError::Config { line: None, reason };
        self.check().map_err(config)?;
        tx_power(self.tx_power_dbm)
    }

    /// Value checks except tx power and channel (typed).
    fn check(&self) -> Result<(), String> {
        if self.id.is_empty() {
            return Err("access point id must not be empty".to_string());
        }
        if self.ssid.is_empty() || self.ssid.len() > 32 {
            return Err(format!(
                "ssid of '{}' must have 1 to 32 bytes, has {}",
                self.id,
                self.ssid.len()
            ));
        }
        let printable = self.psk.bytes().all(|b| (0x20..0x7f).contains(&b));
        if !self.psk.is_empty() && (!(8..=63).contains(&self.psk.len()) || !printable) {
            return Err(format!(
                "psk of '{}' must be empty (open) or 8 to 63 printable ASCII characters",
                self.id
            ));
        }
        position(&self.position)?;
        in_range("antenna_gain_dbi", self.antenna_gain_dbi, -20.0, 20.0)?;
        if let Some(sensitivity) = self.sensitivity_dbm {
            in_range("sensitivity_dbm", sensitivity, -120.0, 0.0)?;
        }
        let [a, _, _, d] = self.address;
        if a == 0 || a == 127 || a >= 224 || d == 0 || d == 255 || (100..200).contains(&d) {
            let [a, b, c, d] = self.address;
            return Err(format!(
                "address {a}.{b}.{c}.{d} of '{}' is no unicast host address outside .100 to .199",
                self.id
            ));
        }
        Ok(())
    }
}

impl RadioConfig {
    /// Reads the `[radio]` part of a co-simulation file. `Ok(None)`: the
    /// file has none of `[radio]`, `[[radio.node]]`, `[[radio.wall]]`,
    /// `[[radio.interferer]]`. A leading UTF-8 BOM is skipped.
    pub fn parse(text: &str) -> Result<Option<Self>, RadioError> {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let tables = read_tables(text)?;
        let Some(tables) = tables else {
            return Ok(None);
        };
        let (config, lines) = build(tables)?;
        config.check(&lines)?;
        Ok(Some(config))
    }

    /// `parse` of a file; `EMU069` if it cannot be read.
    pub fn load(path: &std::path::Path) -> Result<Option<Self>, RadioError> {
        let text = std::fs::read_to_string(path).map_err(|error| RadioError::Read {
            path: path.display().to_string(),
            reason: error.to_string(),
        })?;
        Self::parse(&text)
    }

    /// Checks values and ranges. `Medium::new` calls it too.
    pub fn validate(&self) -> Result<(), RadioError> {
        self.check(&Lines::default())
    }

    /// `validate`; value errors name the line from `lines` if the value
    /// came from config text (emu#035).
    fn check(&self, lines: &Lines) -> Result<(), RadioError> {
        let at = |place: Place, key: &str| {
            let line = lines.line(place, key);
            move |reason: String| RadioError::Config { line, reason }
        };
        let ranged = |place: Place, key: &str, value: f64, min: f64, max: f64| {
            in_range(key, value, min, max).map_err(at(place, key))
        };
        let radio = [
            ("path_loss_exponent", self.path_loss_exponent, 1.0, 6.0),
            ("sensitivity_dbm", self.sensitivity_dbm, -120.0, 0.0),
            ("sinr_threshold_db", self.sinr_threshold_db, -10.0, 50.0),
            ("noise_figure_db", self.noise_figure_db, 0.0, 30.0),
            ("loss_rate", self.loss_rate, 0.0, 1.0),
        ];
        for (key, value, min, max) in radio {
            ranged(Place::Radio, key, value, min, max)?;
        }
        for (index, node) in self.nodes.iter().enumerate() {
            let place = Place::Node(index);
            if node.id.is_empty() {
                return Err(at(place, "id")("node id must not be empty".to_string()));
            }
            if self.nodes[..index].iter().any(|other| other.id == node.id) {
                return Err(RadioError::DuplicateNode {
                    id: node.id.clone(),
                });
            }
            position(&node.position).map_err(at(place, "position"))?;
            tx_power(node.tx_power_dbm)?;
            ranged(
                place,
                "antenna_gain_dbi",
                node.antenna_gain_dbi,
                -20.0,
                20.0,
            )?;
            if let Some(sensitivity) = node.sensitivity_dbm {
                ranged(place, "sensitivity_dbm", sensitivity, -120.0, 0.0)?;
            }
        }
        for (index, wall) in self.walls.iter().enumerate() {
            let place = Place::Wall(index);
            position(&wall.from).map_err(at(place, "from"))?;
            position(&wall.to).map_err(at(place, "to"))?;
            ranged(place, "loss_db", wall.loss_db, 0.0, 200.0)?;
            if wall.from == wall.to {
                return Err(RadioError::ZeroLengthWall { index: index + 1 });
            }
        }
        for (index, interferer) in self.interferers.iter().enumerate() {
            let place = Place::Interferer(index);
            position(&interferer.position).map_err(at(place, "position"))?;
            tx_power(interferer.power_dbm)?;
            match &interferer.kind {
                InterfererKind::Router {
                    duty, period_ps, ..
                } => {
                    ranged(place, "duty", *duty, 0.0, 1.0)?;
                    if *period_ps == 0 {
                        return Err(at(place, "period_us")(
                            "period_us must be at least 1".to_string(),
                        ));
                    }
                }
                InterfererKind::Microwave {
                    mains_hz,
                    sweep_mhz: (lo, hi),
                } => {
                    if !(1..=1000).contains(mains_hz) {
                        return Err(at(place, "mains_hz")(format!(
                            "mains_hz {mains_hz} out of range 1..1000"
                        )));
                    }
                    ranged(place, "sweep_mhz", *lo, 2300.0, 2600.0)?;
                    ranged(place, "sweep_mhz", *hi, 2300.0, 2600.0)?;
                    if lo > hi {
                        return Err(at(place, "sweep_mhz")(format!(
                            "sweep_mhz {lo} is above {hi}"
                        )));
                    }
                }
            }
        }
        Ok(())
    }
}

/// Table of a config value: `[radio]` or the index of an array table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    Radio,
    Node(usize),
    Wall(usize),
    Interferer(usize),
}

/// Line of every key read from config text.
#[derive(Default)]
struct Lines(Vec<(Place, String, usize)>);

impl Lines {
    fn line(&self, place: Place, key: &str) -> Option<usize> {
        self.0
            .iter()
            .find(|(p, k, _)| *p == place && k == key)
            .map(|(_, _, line)| *line)
    }

    fn add(&mut self, place: Place, table: &Table) {
        for (key, _, line) in &table.keys {
            self.0.push((place, key.clone(), *line));
        }
    }
}

fn in_range(name: &str, value: f64, min: f64, max: f64) -> Result<(), String> {
    if value.is_finite() && (min..=max).contains(&value) {
        Ok(())
    } else {
        Err(format!("{name} {value} out of range {min}..{max}"))
    }
}

fn tx_power(dbm: f64) -> Result<(), RadioError> {
    if dbm.is_finite() && (TX_POWER_MIN_DBM..=TX_POWER_MAX_DBM).contains(&dbm) {
        Ok(())
    } else {
        Err(RadioError::TxPower { dbm })
    }
}

/// Every coordinate finite and within +-`POSITION_LIMIT_M`; else the
/// reason.
fn position(values: &[f64]) -> Result<(), String> {
    if let Some(value) = values.iter().find(|value| !value.is_finite()) {
        return Err(format!("position {value} is not a finite number"));
    }
    match values.iter().find(|value| value.abs() > POSITION_LIMIT_M) {
        Some(value) => {
            // Exponent form for huge values: 1e200, not 201 digits.
            let shown = if value.abs() >= 1e15 {
                format!("{value:e}")
            } else {
                format!("{value}")
            };
            Err(format!(
                "position {shown} m out of range -{POSITION_LIMIT_M}..{POSITION_LIMIT_M} m"
            ))
        }
        None => Ok(()),
    }
}

// ------------------------------------------------------------- reader

#[derive(Clone, Debug, PartialEq)]
enum Value {
    Text(String),
    /// Number and, if written without fraction or exponent, its integer.
    Number(f64, Option<i64>),
    /// Valid TOML, but no radio key takes a boolean.
    Bool,
    Numbers(Vec<f64>),
}

/// One `[radio]` or `[[radio.x]]` table: header line and keys.
struct Table {
    line: usize,
    name: &'static str,
    keys: Vec<(String, Value, usize)>,
}

struct Tables {
    radio: Option<Table>,
    nodes: Vec<Table>,
    walls: Vec<Table>,
    interferers: Vec<Table>,
    /// `[[radio.ap]]` (emu#025): read by [`AccessPoint::parse`], skipped by
    /// `RadioConfig::parse`.
    aps: Vec<Table>,
}

enum Section {
    /// Keys before the first table: skipped, except a `radio` key.
    Root,
    /// A table outside `radio`: skipped.
    Skip,
    Radio,
    Node,
    Wall,
    Interferer,
    Ap,
}

fn read_tables(text: &str) -> Result<Option<Tables>, RadioError> {
    let mut tables = Tables {
        radio: None,
        nodes: Vec::new(),
        walls: Vec::new(),
        interferers: Vec::new(),
        aps: Vec::new(),
    };
    let mut seen = false;
    let mut section = Section::Root;
    for (index, raw) in text.lines().enumerate() {
        let line = index + 1;
        let content = strip_comment(raw).trim();
        if content.is_empty() {
            continue;
        }
        if let Some((name, double)) = header(content) {
            section = match (name.as_str(), double) {
                ("radio", false) => {
                    if tables.radio.is_some() {
                        return Err(RadioError::config(line, "table [radio] defined twice"));
                    }
                    tables.radio = Some(table(line, "[radio]"));
                    Section::Radio
                }
                ("radio.node", true) => {
                    tables.nodes.push(table(line, "[[radio.node]]"));
                    Section::Node
                }
                ("radio.wall", true) => {
                    tables.walls.push(table(line, "[[radio.wall]]"));
                    Section::Wall
                }
                ("radio.interferer", true) => {
                    tables.interferers.push(table(line, "[[radio.interferer]]"));
                    Section::Interferer
                }
                ("radio.ap", true) => {
                    tables.aps.push(table(line, "[[radio.ap]]"));
                    Section::Ap
                }
                ("radio.node" | "radio.wall" | "radio.interferer" | "radio.ap", false) => {
                    return Err(RadioError::config(
                        line,
                        format!("use [[{name}]] (array of tables)"),
                    ));
                }
                _ if name == "radio" || name.starts_with("radio.") => {
                    let shown = if double {
                        format!("[[{name}]]")
                    } else {
                        format!("[{name}]")
                    };
                    return Err(RadioError::config(line, format!("unknown table {shown}")));
                }
                _ => Section::Skip,
            };
            if !matches!(section, Section::Skip) {
                seen = true;
            }
            continue;
        }
        let target = match section {
            Section::Root => {
                if root_radio_key(content) {
                    return Err(RadioError::config(
                        line,
                        "'radio' as a key is not supported; use [radio] tables",
                    ));
                }
                continue;
            }
            Section::Skip => continue,
            Section::Radio => tables.radio.as_mut(),
            Section::Node => tables.nodes.last_mut(),
            Section::Wall => tables.walls.last_mut(),
            Section::Interferer => tables.interferers.last_mut(),
            Section::Ap => tables.aps.last_mut(),
        };
        let Some(target) = target else {
            continue;
        };
        let (key, value) = key_value(content).map_err(|reason| RadioError::config(line, reason))?;
        if target.keys.iter().any(|(existing, _, _)| *existing == key) {
            return Err(RadioError::config(line, format!("duplicate key '{key}'")));
        }
        target.keys.push((key, value, line));
    }
    Ok(seen.then_some(tables))
}

/// `radio = ...` or a dotted `radio.x = ...` (inline table or dotted key
/// at root; this reader takes `[radio]` tables only).
fn root_radio_key(content: &str) -> bool {
    content
        .split_once('=')
        .and_then(|(key, _)| key.split('.').next())
        .is_some_and(|first| first.trim() == "radio")
}

const fn table(line: usize, name: &'static str) -> Table {
    Table {
        line,
        name,
        keys: Vec::new(),
    }
}

/// Text before a `#` outside a string.
fn strip_comment(line: &str) -> &str {
    let mut in_string = false;
    let mut escaped = false;
    for (index, c) in line.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' if in_string => escaped = true,
            '"' => in_string = !in_string,
            '#' if !in_string => return &line[..index],
            _ => {}
        }
    }
    line
}

/// `[name]` or `[[name]]` with a bare dotted name. Anything else is not a
/// header (it may be a line of a multi-line array in a skipped table).
fn header(content: &str) -> Option<(String, bool)> {
    let (inner, double) = if let Some(rest) = content.strip_prefix("[[") {
        (rest.strip_suffix("]]")?, true)
    } else {
        (content.strip_prefix('[')?.strip_suffix(']')?, false)
    };
    let parts: Vec<&str> = inner.split('.').map(str::trim).collect();
    let bare = |part: &&str| {
        !part.is_empty()
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    };
    parts.iter().all(bare).then(|| (parts.join("."), double))
}

fn key_value(content: &str) -> Result<(String, Value), String> {
    let Some((key, value)) = content.split_once('=') else {
        return Err(format!("expected 'key = value', found '{content}'"));
    };
    let key = key.trim();
    if key.is_empty()
        || !key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return Err(format!("invalid key '{key}'"));
    }
    Ok((key.to_string(), parse_value(value.trim())?))
}

fn parse_value(text: &str) -> Result<Value, String> {
    if let Some(rest) = text.strip_prefix('"') {
        return parse_string(rest).map(Value::Text);
    }
    match text {
        "true" | "false" => return Ok(Value::Bool),
        _ => {}
    }
    if let Some(inner) = text.strip_prefix('[') {
        let Some(inner) = inner.strip_suffix(']') else {
            return Err(format!("array must end on the same line: '{text}'"));
        };
        let inner = inner.trim();
        let inner = inner.strip_suffix(',').unwrap_or(inner);
        if inner.trim().is_empty() {
            return Ok(Value::Numbers(Vec::new()));
        }
        return inner
            .split(',')
            .map(|item| parse_number(item.trim()).map(|(number, _)| number))
            .collect::<Result<_, _>>()
            .map(Value::Numbers);
    }
    parse_number(text).map(|(number, integer)| Value::Number(number, integer))
}

fn parse_string(rest: &str) -> Result<String, String> {
    let mut out = String::new();
    let mut chars = rest.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                let tail: String = chars.collect();
                if tail.trim().is_empty() {
                    return Ok(out);
                }
                return Err(format!("unexpected text after string: '{}'", tail.trim()));
            }
            '\\' => match chars.next() {
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                other => {
                    let shown = other.map(String::from).unwrap_or_default();
                    return Err(format!("unsupported escape '\\{shown}'"));
                }
            },
            _ => out.push(c),
        }
    }
    Err("string without closing '\"'".to_string())
}

fn parse_number(text: &str) -> Result<(f64, Option<i64>), String> {
    let invalid = || format!("'{text}' is not a number");
    let integer = toml_number(text).ok_or_else(invalid)?;
    let clean = text.replace('_', "");
    let number: f64 = clean.parse().map_err(|_| invalid())?;
    if !number.is_finite() {
        return Err(invalid());
    }
    let integer = if integer {
        Some(
            clean
                .parse::<i64>()
                .map_err(|_| format!("integer {text} out of range {}..{}", i64::MIN, i64::MAX))?,
        )
    } else {
        None
    };
    Ok((number, integer))
}

/// TOML decimal integer or float (no `inf`, `nan`, hex, octal, binary):
/// `Some(true)` integer, `Some(false)` float, `None` not a number.
/// Integer part without leading zeros; fraction and exponent need digits;
/// `_` only between digits (TOML 1.0, emu#035).
fn toml_number(text: &str) -> Option<bool> {
    let body = text.strip_prefix(['+', '-']).unwrap_or(text);
    let (mantissa, exponent) = match body.find(['e', 'E']) {
        Some(at) => (&body[..at], Some(&body[at + 1..])),
        None => (body, None),
    };
    let (int, fraction) = match mantissa.split_once('.') {
        Some((int, fraction)) => (int, Some(fraction)),
        None => (mantissa, None),
    };
    let int_ok = digits(int) && (int == "0" || !int.starts_with('0'));
    let fraction_ok = fraction.is_none_or(digits);
    let exponent_ok = exponent.is_none_or(|e| digits(e.strip_prefix(['+', '-']).unwrap_or(e)));
    (int_ok && fraction_ok && exponent_ok).then_some(fraction.is_none() && exponent.is_none())
}

/// Decimal digits, `_` only between two digits.
fn digits(text: &str) -> bool {
    let bytes = text.as_bytes();
    !bytes.is_empty()
        && bytes.iter().enumerate().all(|(k, &b)| {
            b.is_ascii_digit()
                || (b == b'_'
                    && k > 0
                    && bytes.get(k - 1).is_some_and(u8::is_ascii_digit)
                    && bytes.get(k + 1).is_some_and(u8::is_ascii_digit))
        })
}

// ------------------------------------------------------------- builder

/// Typed access to the keys of one table; reports unknown keys.
struct Reader {
    table: Table,
    used: Vec<String>,
}

impl Reader {
    const fn new(table: Table) -> Self {
        Self {
            table,
            used: Vec::new(),
        }
    }

    fn get(&mut self, key: &str) -> Option<(Value, usize)> {
        self.used.push(key.to_string());
        self.table
            .keys
            .iter()
            .find(|(name, _, _)| name == key)
            .map(|(_, value, line)| (value.clone(), *line))
    }

    /// Line of `key`, else of the table header.
    fn line(&self, key: &str) -> usize {
        self.table
            .keys
            .iter()
            .find(|(name, _, _)| name == key)
            .map_or(self.table.line, |(_, _, line)| *line)
    }

    fn missing(&self, key: &str) -> RadioError {
        RadioError::config(
            self.table.line,
            format!("{} needs '{key}'", self.table.name),
        )
    }

    fn number(&mut self, key: &str) -> Result<Option<f64>, RadioError> {
        match self.get(key) {
            None => Ok(None),
            Some((Value::Number(number, _), _)) => Ok(Some(number)),
            Some((_, line)) => Err(RadioError::config(
                line,
                format!("'{key}' must be a number"),
            )),
        }
    }

    fn integer(&mut self, key: &str) -> Result<Option<i64>, RadioError> {
        match self.get(key) {
            None => Ok(None),
            Some((Value::Number(_, Some(integer)), _)) => Ok(Some(integer)),
            Some((_, line)) => Err(RadioError::config(
                line,
                format!("'{key}' must be an integer"),
            )),
        }
    }

    fn text(&mut self, key: &str) -> Result<Option<String>, RadioError> {
        match self.get(key) {
            None => Ok(None),
            Some((Value::Text(text), _)) => Ok(Some(text)),
            Some((_, line)) => Err(RadioError::config(
                line,
                format!("'{key}' must be a string"),
            )),
        }
    }

    fn numbers<const N: usize>(&mut self, key: &str) -> Result<Option<[f64; N]>, RadioError> {
        match self.get(key) {
            None => Ok(None),
            Some((Value::Numbers(numbers), line)) => numbers.try_into().map(Some).map_err(|_| {
                RadioError::config(line, format!("'{key}' must be an array of {N} numbers"))
            }),
            Some((_, line)) => Err(RadioError::config(
                line,
                format!("'{key}' must be an array of {N} numbers"),
            )),
        }
    }

    /// Error for the first key that was never asked for.
    fn finish(self) -> Result<(), RadioError> {
        match self
            .table
            .keys
            .iter()
            .find(|(name, _, _)| !self.used.contains(name))
        {
            Some((name, _, line)) => Err(RadioError::config(
                *line,
                format!("unknown key '{name}' in {}", self.table.name),
            )),
            None => Ok(()),
        }
    }
}

fn build(tables: Tables) -> Result<(RadioConfig, Lines), RadioError> {
    let mut config = RadioConfig::default();
    let mut lines = Lines::default();
    if let Some(radio) = &tables.radio {
        lines.add(Place::Radio, radio);
    }
    for (place, list) in [
        (Place::Node as fn(usize) -> Place, &tables.nodes),
        (Place::Wall, &tables.walls),
        (Place::Interferer, &tables.interferers),
    ] {
        for (index, table) in list.iter().enumerate() {
            lines.add(place(index), table);
        }
    }
    if let Some(radio) = tables.radio {
        let mut r = Reader::new(radio);
        if let Some(seed) = r.integer("seed")? {
            config.seed = u64::try_from(seed).map_err(|_| {
                RadioError::config(
                    r.line("seed"),
                    format!("seed {seed} out of range 0..{}", i64::MAX),
                )
            })?;
        }
        let defaults = [
            ("path_loss_exponent", &mut config.path_loss_exponent),
            ("sensitivity_dbm", &mut config.sensitivity_dbm),
            ("sinr_threshold_db", &mut config.sinr_threshold_db),
            ("noise_figure_db", &mut config.noise_figure_db),
            ("loss_rate", &mut config.loss_rate),
        ];
        for (key, slot) in defaults {
            if let Some(value) = r.number(key)? {
                *slot = value;
            }
        }
        r.finish()?;
    }
    for table in tables.nodes {
        let mut r = Reader::new(table);
        let id = r.text("id")?.ok_or_else(|| r.missing("id"))?;
        let position = r
            .numbers::<3>("position")?
            .ok_or_else(|| r.missing("position"))?;
        let mut node = Node::new(&id, position);
        if let Some(power) = r.number("tx_power_dbm")? {
            node.tx_power_dbm = power;
        }
        if let Some(gain) = r.number("antenna_gain_dbi")? {
            node.antenna_gain_dbi = gain;
        }
        node.sensitivity_dbm = r.number("sensitivity_dbm")?;
        r.finish()?;
        config.nodes.push(node);
    }
    for table in tables.walls {
        let mut r = Reader::new(table);
        let from = r.numbers::<2>("from")?.ok_or_else(|| r.missing("from"))?;
        let to = r.numbers::<2>("to")?.ok_or_else(|| r.missing("to"))?;
        let loss_db = r.number("loss_db")?.ok_or_else(|| r.missing("loss_db"))?;
        r.finish()?;
        config.walls.push(Wall { from, to, loss_db });
    }
    for table in tables.interferers {
        config.interferers.push(interferer(Reader::new(table))?);
    }
    Ok((config, lines))
}

fn access_point(mut r: Reader, k: usize) -> Result<AccessPoint, RadioError> {
    let header = r.table.line;
    let id = r.text("id")?.unwrap_or_else(|| format!("ap{k}"));
    let ssid = r.text("ssid")?.ok_or_else(|| r.missing("ssid"))?;
    let channel = r.integer("channel")?.ok_or_else(|| r.missing("channel"))?;
    let channel = Channel::wifi(channel)?;
    let position = r
        .numbers::<3>("position")?
        .ok_or_else(|| r.missing("position"))?;
    let mut ap = AccessPoint::new(&id, &ssid, channel);
    ap.position = position;
    if let Some(psk) = r.text("psk")? {
        ap.psk = psk;
    }
    if let Some(power) = r.number("tx_power_dbm")? {
        ap.tx_power_dbm = power;
    }
    if let Some(gain) = r.number("antenna_gain_dbi")? {
        ap.antenna_gain_dbi = gain;
    }
    ap.sensitivity_dbm = r.number("sensitivity_dbm")?;
    if let Some(bridge) = r.text("bridge")? {
        ap.bridge = match bridge.as_str() {
            "none" => HostBridge::None,
            "nat" => HostBridge::Nat,
            "tap" => HostBridge::Tap,
            other => {
                return Err(RadioError::config(
                    r.line("bridge"),
                    format!("unknown bridge '{other}' (none, nat or tap)"),
                ));
            }
        };
    }
    if let Some(address) = r.text("address")? {
        ap.address = parse_ipv4(&address).ok_or_else(|| {
            RadioError::config(r.line("address"), format!("'{address}' is no IPv4 address"))
        })?;
    }
    tx_power(ap.tx_power_dbm)?;
    if let Err(reason) = ap.check() {
        // The line of the key the reason names, else the table header.
        let key = [
            "ssid",
            "psk",
            "position",
            "antenna_gain_dbi",
            "sensitivity_dbm",
            "address",
            "id",
        ]
        .into_iter()
        .find(|key| reason.starts_with(key) || reason.contains(&format!("{key} ")))
        .unwrap_or("id");
        let line = if r.table.keys.iter().any(|(name, _, _)| name == key) {
            r.line(key)
        } else {
            header
        };
        return Err(RadioError::config(line, reason));
    }
    r.finish()?;
    Ok(ap)
}

/// `a.b.c.d`, each 0 to 255.
fn parse_ipv4(text: &str) -> Option<[u8; 4]> {
    let parts: Vec<u8> = text
        .split('.')
        .map(|part| {
            (!part.is_empty() && part.len() <= 3 && part.bytes().all(|b| b.is_ascii_digit()))
                .then(|| part.parse().ok())
                .flatten()
        })
        .collect::<Option<_>>()?;
    parts.try_into().ok()
}

fn interferer(mut r: Reader) -> Result<Interferer, RadioError> {
    let kind = r.text("kind")?.ok_or_else(|| r.missing("kind"))?;
    let position = r
        .numbers::<3>("position")?
        .ok_or_else(|| r.missing("position"))?;
    let power_dbm = r
        .number("power_dbm")?
        .ok_or_else(|| r.missing("power_dbm"))?;
    let kind = match kind.as_str() {
        "router" => {
            let channel = r.integer("channel")?.ok_or_else(|| r.missing("channel"))?;
            let channel = Channel::wifi(channel)?;
            let duty = r.number("duty")?.unwrap_or(1.0);
            let period_us = r.integer("period_us")?.unwrap_or(1000);
            let period_ps = u64::try_from(period_us)
                .ok()
                .and_then(|us| us.checked_mul(1_000_000))
                .ok_or_else(|| {
                    RadioError::config(
                        r.line("period_us"),
                        format!(
                            "period_us {period_us} out of range 1..{}",
                            u64::MAX / 1_000_000
                        ),
                    )
                })?;
            InterfererKind::Router {
                channel,
                duty,
                period_ps,
            }
        }
        "microwave" => {
            let mains_hz = r.integer("mains_hz")?.unwrap_or(50);
            let mains_hz = u64::try_from(mains_hz).map_err(|_| {
                RadioError::config(
                    r.line("mains_hz"),
                    format!("mains_hz {mains_hz} out of range 1..1000"),
                )
            })?;
            let [lo, hi] = r.numbers::<2>("sweep_mhz")?.unwrap_or([2440.0, 2480.0]);
            InterfererKind::Microwave {
                mains_hz,
                sweep_mhz: (lo, hi),
            }
        }
        other => {
            let line = r.table.line;
            return Err(RadioError::config(
                line,
                format!("unknown interferer kind '{other}' (router or microwave)"),
            ));
        }
    };
    r.finish()?;
    Ok(Interferer {
        position,
        power_dbm,
        kind,
    })
}
