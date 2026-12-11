// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! `docs/radio.md` and the trace schema (emu#024 R5, R6): the example config
//! parses, trace lines match the schema, links are valid.

// clippy.toml covers only test functions, not their helpers.
#![allow(clippy::unwrap_used, clippy::panic)]

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use mspice_emu_bridge::protocol::item::{Item, from_json};
use mspice_emu_bridge::radio::{Channel, Medium, RadioConfig};

fn docs() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs")
}

fn read(name: &str) -> String {
    fs::read_to_string(docs().join(name)).unwrap()
}

/// File in the temp folder, unique per test process.
fn temp_file(name: &str, text: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("mspice-emu-radio-{}-{name}", std::process::id()));
    fs::write(&path, text).unwrap();
    path
}

/// The fenced block after the first line that starts with "```<lang>".
fn code_block(markdown: &str, lang: &str) -> String {
    let fence = format!("```{lang}");
    let start = markdown.find(&fence).unwrap() + fence.len();
    let end = start + markdown[start..].find("```").unwrap();
    markdown[start..end].trim_start_matches('\n').to_string()
}

// ---------------------------------------------------------------- config

#[test]
fn example_config_in_the_docs_parses() {
    let config = RadioConfig::parse(&code_block(&read("radio.md"), "toml"))
        .unwrap()
        .unwrap();
    let ids: Vec<&str> = config.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(ids, ["esp1", "esp2"]);
    assert_eq!((config.walls.len(), config.interferers.len()), (1, 2));
    let medium = Medium::new(config).unwrap();
    // 10 m, free space, 10 dB wall.
    let rssi = medium
        .rssi_dbm("esp1", "esp2", Channel::wifi(6).unwrap())
        .unwrap();
    assert!((rssi - (20.0 - 60.185 - 10.0)).abs() < 0.01, "{rssi}");
}

#[test]
fn load_reads_a_file() {
    let path = temp_file(
        "load.toml",
        "[[radio.node]]\nid = \"a\"\nposition = [0, 0, 0]\n",
    );
    let config = RadioConfig::load(&path).unwrap().unwrap();
    fs::remove_file(&path).unwrap();
    assert_eq!(config.nodes[0].id, "a");
}

#[test]
fn load_of_a_missing_file_fails() {
    let path = std::env::temp_dir().join("mspice-emu-radio-missing.toml");
    let error = RadioConfig::load(&path).unwrap_err();
    let reason = fs::read_to_string(&path).unwrap_err().to_string();
    assert_eq!(
        (error.code(), error.to_string()),
        (
            "EMU069",
            format!("cannot read '{}': {reason}", path.display())
        )
    );
}

// ---------------------------------------------------------------- trace

fn field<'a>(map: &'a [(String, Item)], key: &str) -> Option<&'a Item> {
    map.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

/// Checks one trace line against the subset of JSON Schema used by
/// `radio-trace.schema.json`: required, properties with type and enum,
/// no other fields.
fn check_line(schema: &Item, line: &str) -> Result<(), String> {
    let Item::Map(schema) = schema else {
        return Err("schema is not an object".to_string());
    };
    let Some(Item::List(required)) = field(schema, "required") else {
        return Err("schema has no 'required'".to_string());
    };
    let Some(Item::Map(properties)) = field(schema, "properties") else {
        return Err("schema has no 'properties'".to_string());
    };
    let Ok(Item::Map(record)) = from_json(line.as_bytes()) else {
        return Err("not a JSON object".to_string());
    };
    for name in required {
        let Item::Text(name) = name else {
            return Err("schema 'required' holds a non-string".to_string());
        };
        if field(&record, name).is_none() {
            return Err(format!("missing field '{name}'"));
        }
    }
    for (name, value) in &record {
        let Some(Item::Map(rule)) = field(properties, name) else {
            return Err(format!("field '{name}' not in schema"));
        };
        let ok = match field(rule, "type") {
            Some(Item::Text(t)) if t == "integer" => matches!(value, Item::Int(_)),
            Some(Item::Text(t)) if t == "number" => matches!(value, Item::Int(_) | Item::Float(_)),
            Some(Item::Text(t)) if t == "string" => matches!(value, Item::Text(_)),
            _ => false,
        };
        if !ok {
            return Err(format!("field '{name}' has the wrong type"));
        }
        if let Some(Item::List(allowed)) = field(rule, "enum")
            && !allowed.contains(value)
        {
            return Err(format!("field '{name}' is not one of the allowed values"));
        }
    }
    Ok(())
}

fn check_trace(schema_text: &str, trace: &str) -> Result<usize, String> {
    let schema = from_json(schema_text.trim().as_bytes()).map_err(|_| "schema is not JSON")?;
    for (index, line) in trace.lines().enumerate() {
        check_line(&schema, line).map_err(|e| format!("line {}: {e}", index + 1))?;
    }
    Ok(trace.lines().count())
}

#[derive(Clone, Default)]
struct Sink(Arc<Mutex<Vec<u8>>>);

impl Write for Sink {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Trace of the docs example: every result kind except `interference`
/// would need more setup, so the lines cover `ok` and `collision`.
fn sample_trace() -> String {
    let config = RadioConfig::parse(&code_block(&read("radio.md"), "toml"))
        .unwrap()
        .unwrap();
    let mut medium = Medium::new(config).unwrap();
    let sink = Sink::default();
    medium.set_trace(Box::new(sink.clone()));
    let ch1 = Channel::wifi(1).unwrap();
    medium.send("esp1", ch1, 0, &[1; 20], 1_000_000).unwrap();
    medium.send("esp2", ch1, 0, &[2; 20], 1_000_000).unwrap();
    medium
        .send(
            "esp1",
            Channel::ble(37).unwrap(),
            1_000_000_000,
            &[3],
            1_000_000,
        )
        .unwrap();
    // TC-033-1: esp2 runs past the BLE frame before it closes. Since emu#033
    // a node closed at 0 ps no longer hears a frame that starts later.
    medium.advance("esp2", 2_000_000_000).unwrap();
    medium.close("esp1").unwrap();
    medium.close("esp2").unwrap();
    String::from_utf8(sink.0.lock().unwrap().clone()).unwrap()
}

#[test]
fn trace_matches_the_schema() {
    let trace = sample_trace();
    assert_eq!(check_trace(&read("radio-trace.schema.json"), &trace), Ok(3));
    assert!(trace.contains("\"result\":\"collision\""), "{trace}");
    assert!(trace.contains("\"result\":\"ok\""), "{trace}");
}

#[test]
fn trace_example_in_the_docs_matches_the_schema() {
    let example = code_block(&read("radio.md"), "json");
    assert_eq!(
        check_trace(&read("radio-trace.schema.json"), &example),
        Ok(1)
    );
}

#[test]
fn trace_check_fails_with_a_renamed_schema_field() {
    let schema = read("radio-trace.schema.json").replace("\"rssi\"", "\"rssi_dbm\"");
    let path = temp_file("schema.json", &schema);
    let copy = fs::read_to_string(&path).unwrap();
    fs::remove_file(&path).unwrap();
    assert_eq!(
        check_trace(&copy, &sample_trace()),
        Err("line 1: missing field 'rssi_dbm'".to_string())
    );
}

#[test]
fn trace_check_rejects_wrong_lines() {
    let schema = read("radio-trace.schema.json");
    let good = code_block(&read("radio.md"), "json");
    let cases = [
        (
            good.replace("\"ok\"", "\"maybe\""),
            "line 1: field 'result' is not one of the allowed values",
        ),
        (
            good.replace("\"len\":20", "\"len\":\"20\""),
            "line 1: field 'len' has the wrong type",
        ),
        (
            good.replace("}", ",\"extra\":1}"),
            "line 1: field 'extra' not in schema",
        ),
        (
            good.replace("\"src\":\"n1\",", ""),
            "line 1: missing field 'src'",
        ),
    ];
    for (line, message) in cases {
        assert_eq!(
            check_trace(&schema, &line),
            Err(message.to_string()),
            "{line}"
        );
    }
}

// ---------------------------------------------------------------- links

/// GitHub heading anchor.
fn slug(heading: &str) -> String {
    heading
        .trim()
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == ' ' || *c == '-' || *c == '_')
        .map(|c| if c == ' ' { '-' } else { c })
        .collect()
}

fn anchors(markdown: &str) -> Vec<String> {
    markdown
        .lines()
        .filter_map(|l| l.strip_prefix('#'))
        .map(|l| slug(l.trim_start_matches('#')))
        .collect()
}

/// Broken relative links and anchors in `markdown`; paths relative to
/// `base`. Web links are not fetched.
fn broken_links(markdown: &str, base: &Path) -> Vec<String> {
    let mut broken = Vec::new();
    let mut in_code = false;
    for line in markdown.lines() {
        if line.starts_with("```") {
            in_code = !in_code;
            continue;
        }
        if in_code {
            continue;
        }
        let mut rest = line;
        while let Some(start) = rest.find("](") {
            let after = &rest[start + 2..];
            let Some(end) = after.find(')') else { break };
            let target = &after[..end];
            rest = &after[end..];
            if target.starts_with("http://") || target.starts_with("https://") {
                continue;
            }
            let (file, anchor) = target.split_once('#').unwrap_or((target, ""));
            let path = if file.is_empty() {
                None
            } else {
                Some(base.join(file))
            };
            let text = match &path {
                Some(path) if !path.exists() => {
                    broken.push(target.to_string());
                    continue;
                }
                Some(_) if anchor.is_empty() => continue,
                Some(path) => fs::read_to_string(path).unwrap_or_default(),
                None => markdown.to_string(),
            };
            if !anchors(&text).contains(&anchor.to_string()) {
                broken.push(target.to_string());
            }
        }
    }
    broken
}

#[test]
fn links_in_radio_docs_are_valid() {
    assert_eq!(
        broken_links(&read("radio.md"), &docs()),
        Vec::<String>::new()
    );
}

#[test]
fn link_check_names_a_broken_link() {
    let text = read("radio.md")
        + "\nSee [gone](no-such-file.md), [anchor](#no-such-section) and [ok](#trace).\n";
    let path = temp_file("radio.md", &text);
    let copy = fs::read_to_string(&path).unwrap();
    fs::remove_file(&path).unwrap();
    assert_eq!(
        broken_links(&copy, &docs()),
        ["no-such-file.md", "#no-such-section"]
    );
}
