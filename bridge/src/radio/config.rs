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

impl RadioConfig {
    /// Reads the `[radio]` part of a co-simulation file. `Ok(None)`: the
    /// file has no `[radio]` table.
    pub fn parse(text: &str) -> Result<Option<Self>, RadioError> {
        let tables = read_tables(text)?;
        let Some(tables) = tables else {
            return Ok(None);
        };
        let config = build(tables)?;
        config.validate()?;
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
        in_range("path_loss_exponent", self.path_loss_exponent, 1.0, 6.0)?;
        in_range("sensitivity_dbm", self.sensitivity_dbm, -120.0, 0.0)?;
        in_range("sinr_threshold_db", self.sinr_threshold_db, -10.0, 50.0)?;
        in_range("noise_figure_db", self.noise_figure_db, 0.0, 30.0)?;
        in_range("loss_rate", self.loss_rate, 0.0, 1.0)?;
        for (index, node) in self.nodes.iter().enumerate() {
            if node.id.is_empty() {
                return Err(RadioError::value("node id must not be empty"));
            }
            if self.nodes[..index].iter().any(|other| other.id == node.id) {
                return Err(RadioError::DuplicateNode {
                    id: node.id.clone(),
                });
            }
            position(&node.position)?;
            tx_power(node.tx_power_dbm)?;
            in_range("antenna_gain_dbi", node.antenna_gain_dbi, -20.0, 20.0)?;
            if let Some(sensitivity) = node.sensitivity_dbm {
                in_range("sensitivity_dbm", sensitivity, -120.0, 0.0)?;
            }
        }
        for (index, wall) in self.walls.iter().enumerate() {
            position(&wall.from)?;
            position(&wall.to)?;
            in_range("loss_db", wall.loss_db, 0.0, 200.0)?;
            if wall.from == wall.to {
                return Err(RadioError::ZeroLengthWall { index: index + 1 });
            }
        }
        for interferer in &self.interferers {
            position(&interferer.position)?;
            tx_power(interferer.power_dbm)?;
            match &interferer.kind {
                InterfererKind::Router {
                    duty, period_ps, ..
                } => {
                    in_range("duty", *duty, 0.0, 1.0)?;
                    if *period_ps == 0 {
                        return Err(RadioError::value("period_us must be at least 1"));
                    }
                }
                InterfererKind::Microwave {
                    mains_hz,
                    sweep_mhz: (lo, hi),
                } => {
                    if !(1..=1000).contains(mains_hz) {
                        return Err(RadioError::value(format!(
                            "mains_hz {mains_hz} out of range 1..1000"
                        )));
                    }
                    in_range("sweep_mhz", *lo, 2300.0, 2600.0)?;
                    in_range("sweep_mhz", *hi, 2300.0, 2600.0)?;
                    if lo > hi {
                        return Err(RadioError::value(format!("sweep_mhz {lo} is above {hi}")));
                    }
                }
            }
        }
        Ok(())
    }
}

fn in_range(name: &str, value: f64, min: f64, max: f64) -> Result<(), RadioError> {
    if value.is_finite() && (min..=max).contains(&value) {
        Ok(())
    } else {
        Err(RadioError::value(format!(
            "{name} {value} out of range {min}..{max}"
        )))
    }
}

fn tx_power(dbm: f64) -> Result<(), RadioError> {
    if dbm.is_finite() && (TX_POWER_MIN_DBM..=TX_POWER_MAX_DBM).contains(&dbm) {
        Ok(())
    } else {
        Err(RadioError::TxPower { dbm })
    }
}

fn position(values: &[f64]) -> Result<(), RadioError> {
    if let Some(value) = values.iter().find(|value| !value.is_finite()) {
        return Err(RadioError::value(format!(
            "position {value} is not a finite number"
        )));
    }
    position_limit(values).map_err(RadioError::value)
}

/// Every coordinate within +-`POSITION_LIMIT_M`; else the reason.
fn position_limit(values: &[f64]) -> Result<(), String> {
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
}

enum Section {
    /// Root keys or a table outside `radio`: skipped.
    Skip,
    Radio,
    Node,
    Wall,
    Interferer,
}

fn read_tables(text: &str) -> Result<Option<Tables>, RadioError> {
    let mut tables = Tables {
        radio: None,
        nodes: Vec::new(),
        walls: Vec::new(),
        interferers: Vec::new(),
    };
    let mut seen = false;
    let mut section = Section::Skip;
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
                ("radio.node" | "radio.wall" | "radio.interferer", false) => {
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
            Section::Skip => continue,
            Section::Radio => tables.radio.as_mut(),
            Section::Node => tables.nodes.last_mut(),
            Section::Wall => tables.walls.last_mut(),
            Section::Interferer => tables.interferers.last_mut(),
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
    let digits_only = text
        .trim_start_matches(['+', '-'])
        .chars()
        .all(|c| c.is_ascii_digit() || c == '_');
    // TOML: '_' only between digits.
    let bad_underscore = text.starts_with('_')
        || text.ends_with('_')
        || text.contains("__")
        || text.contains("_.")
        || text.contains("._");
    if text.is_empty() || bad_underscore {
        return Err(invalid());
    }
    let clean = text.replace('_', "");
    if !clean
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '+' | '-' | '.' | 'e' | 'E'))
    {
        return Err(invalid());
    }
    let number: f64 = clean.parse().map_err(|_| invalid())?;
    if !number.is_finite() {
        return Err(invalid());
    }
    let integer = if digits_only {
        Some(clean.parse::<i64>().map_err(|_| invalid())?)
    } else {
        None
    };
    Ok((number, integer))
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

    /// `numbers` within the position limit; errors name the line.
    fn position<const N: usize>(&mut self, key: &str) -> Result<Option<[f64; N]>, RadioError> {
        let line = self.table.keys.iter().find(|(name, _, _)| name == key);
        let line = line.map_or(self.table.line, |(_, _, line)| *line);
        let values = self.numbers::<N>(key)?;
        if let Some(values) = &values {
            position_limit(values).map_err(|reason| RadioError::config(line, reason))?;
        }
        Ok(values)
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

fn build(tables: Tables) -> Result<RadioConfig, RadioError> {
    let mut config = RadioConfig::default();
    if let Some(radio) = tables.radio {
        let mut r = Reader::new(radio);
        if let Some(seed) = r.integer("seed")? {
            config.seed = u64::try_from(seed).map_err(|_| {
                RadioError::value(format!("seed {seed} out of range 0..{}", i64::MAX))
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
            .position::<3>("position")?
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
        let from = r.position::<2>("from")?.ok_or_else(|| r.missing("from"))?;
        let to = r.position::<2>("to")?.ok_or_else(|| r.missing("to"))?;
        let loss_db = r.number("loss_db")?.ok_or_else(|| r.missing("loss_db"))?;
        r.finish()?;
        config.walls.push(Wall { from, to, loss_db });
    }
    for table in tables.interferers {
        config.interferers.push(interferer(Reader::new(table))?);
    }
    Ok(config)
}

fn interferer(mut r: Reader) -> Result<Interferer, RadioError> {
    let kind = r.text("kind")?.ok_or_else(|| r.missing("kind"))?;
    let position = r
        .position::<3>("position")?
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
                .ok_or_else(|| RadioError::value(format!("period_us {period_us} out of range")))?;
            InterfererKind::Router {
                channel,
                duty,
                period_ps,
            }
        }
        "microwave" => {
            let mains_hz = r.integer("mains_hz")?.unwrap_or(50);
            let mains_hz = u64::try_from(mains_hz).map_err(|_| {
                RadioError::value(format!("mains_hz {mains_hz} out of range 1..1000"))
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
