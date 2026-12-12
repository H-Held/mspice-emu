// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! Runtime memory report (emu#022 R4). Firmware with the `mspice_mem`
//! component (`examples/components/mspice_mem`, an ESP-IDF idle hook)
//! prints a line on UART0 whenever a value changed:
//!
//! `mspice-mem v1 internal_free=<n> internal_min=<n> spiram_cfg=<0|1>
//! spiram_total=<n> spiram_free=<n> spiram_min=<n> main_stack_min=<n>`
//!
//! (one line). Values in bytes; `*_min` are ESP-IDF's high-water marks
//! (`heap_caps_get_minimum_free_size`, `uxTaskGetStackHighWaterMark`).
//! [`Watch`] reads UART0 output and keeps the first and the last line.

use std::fmt::Write as _;

use super::json_string;
use crate::module::Module;

/// Start of a report line.
pub const MARKER: &str = "mspice-mem v1 ";
/// Longest line kept; longer output without a newline is not a report.
const LINE_MAX: usize = 512;

/// Values of one report line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Values {
    pub internal_free: u64,
    pub internal_min: u64,
    pub spiram_cfg: bool,
    pub spiram_total: u64,
    pub spiram_free: u64,
    pub spiram_min: u64,
    pub main_stack_min: u64,
}

/// Parses one line (without the newline); `None` if it is no report.
pub fn parse_line(line: &str) -> Option<Values> {
    let rest = line.trim_end_matches('\r');
    let at = rest.find(MARKER)?;
    let mut values = Values::default();
    let mut seen = 0u8;
    for field in rest[at + MARKER.len()..].split_whitespace() {
        let (key, value) = field.split_once('=')?;
        let value: u64 = value.parse().ok()?;
        let (bit, slot) = match key {
            "internal_free" => (0, &mut values.internal_free),
            "internal_min" => (1, &mut values.internal_min),
            "spiram_cfg" => {
                values.spiram_cfg = value != 0;
                seen |= 1 << 2;
                continue;
            }
            "spiram_total" => (3, &mut values.spiram_total),
            "spiram_free" => (4, &mut values.spiram_free),
            "spiram_min" => (5, &mut values.spiram_min),
            "main_stack_min" => (6, &mut values.main_stack_min),
            _ => continue,
        };
        *slot = value;
        seen |= 1 << bit;
    }
    (seen == 0x7f).then_some(values)
}

/// Collects report lines from UART0 bytes.
#[derive(Debug, Default)]
pub struct Watch {
    line: Vec<u8>,
    first: Option<Values>,
    last: Option<Values>,
}

impl Watch {
    pub fn feed(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            if byte == b'\n' {
                if let Some(values) = parse_line(&String::from_utf8_lossy(&self.line)) {
                    self.first.get_or_insert(values);
                    self.last = Some(values);
                }
                self.line.clear();
            } else if self.line.len() < LINE_MAX {
                self.line.push(byte);
            }
        }
    }

    pub fn report(&self, module: Option<&'static Module>) -> RunReport {
        RunReport {
            module,
            first: self.first,
            last: self.last,
        }
    }
}

/// Runtime report at the end of a run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunReport {
    pub module: Option<&'static Module>,
    pub first: Option<Values>,
    pub last: Option<Values>,
}

impl RunReport {
    /// Why the firmware has no PSRAM heap although it uses PSRAM.
    fn spiram_note(&self, last: &Values) -> Option<String> {
        if last.spiram_total != 0 || !last.spiram_cfg {
            return None;
        }
        Some(match self.module {
            Some(module) if module.psram_mib == 0 => {
                format!("firmware uses PSRAM, module '{}' has none", module.name)
            }
            _ => "firmware uses PSRAM, none found".to_string(),
        })
    }

    /// Lines for the run log.
    pub fn text(&self) -> String {
        let mut out = String::new();
        if let Some(module) = self.module {
            out.push_str(&super::module_line(module));
            out.push('\n');
        }
        let (Some(first), Some(last)) = (self.first, self.last) else {
            out.push_str("heap: not reported (firmware lacks hooks)\n");
            return out;
        };
        let _ = writeln!(
            out,
            "heap: internal min free at start {} bytes, min free {} bytes, drop {} bytes",
            first.internal_min,
            last.internal_min,
            first.internal_min.saturating_sub(last.internal_min)
        );
        if last.spiram_total != 0 {
            let _ = writeln!(
                out,
                "heap: spiram {} bytes, min free at start {} bytes, min free {} bytes, drop {} bytes",
                last.spiram_total,
                first.spiram_min,
                last.spiram_min,
                first.spiram_min.saturating_sub(last.spiram_min)
            );
        } else if let Some(note) = self.spiram_note(&last) {
            let _ = writeln!(out, "heap: spiram none ({note})");
        } else {
            out.push_str("heap: spiram not used by the firmware\n");
        }
        let _ = writeln!(
            out,
            "stack: main task min free {} bytes",
            last.main_stack_min
        );
        out
    }

    /// One JSON object.
    pub fn json(&self) -> String {
        let module = self.module.map_or_else(|| "null".to_string(), Module::json);
        let (Some(first), Some(last)) = (self.first, self.last) else {
            return format!("{{\"module\":{module},\"hooks\":false}}");
        };
        let spiram = if last.spiram_total == 0 {
            "null".to_string()
        } else {
            format!(
                "{{\"total\":{},\"start_min_free\":{},\"min_free\":{}}}",
                last.spiram_total, first.spiram_min, last.spiram_min
            )
        };
        let note = self
            .spiram_note(&last)
            .map_or_else(|| "null".to_string(), |note| json_string(&note));
        format!(
            "{{\"module\":{module},\"hooks\":true,\"internal\":{{\"start_min_free\":{},\"min_free\":{}}},\"spiram\":{spiram},\"spiram_note\":{note},\"main_stack_min_free\":{}}}",
            first.internal_min, last.internal_min, last.main_stack_min
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::module::find_module;

    const START: &str = "mspice-mem v1 internal_free=300000 internal_min=299000 spiram_cfg=1 spiram_total=2097152 spiram_free=2090000 spiram_min=2090000 main_stack_min=3000\n";
    const END: &str = "I (5) x: mspice-mem v1 internal_free=197600 internal_min=196600 spiram_cfg=1 spiram_total=2097152 spiram_free=2090000 spiram_min=1000000 main_stack_min=2500\r\n";

    #[test]
    fn reports_first_and_last_line() {
        let mut watch = Watch::default();
        // Split across UART bytes, other output between.
        for chunk in START.as_bytes().chunks(7) {
            watch.feed(chunk);
        }
        watch.feed(b"hello\nmspice-mem v1 internal_free=1\n");
        watch.feed(END.as_bytes());
        let module = find_module("esp32-s3-wroom-1-n8r2").unwrap();
        let report = watch.report(Some(module));
        assert_eq!(
            report.text(),
            format!(
                "{}\n\
                 heap: internal min free at start 299000 bytes, min free 196600 bytes, drop 102400 bytes\n\
                 heap: spiram 2097152 bytes, min free at start 2090000 bytes, min free 1000000 bytes, drop 1090000 bytes\n\
                 stack: main task min free 2500 bytes\n",
                super::super::module_line(module)
            )
        );
        assert_eq!(
            report.json(),
            format!(
                "{{\"module\":{},\"hooks\":true,\"internal\":{{\"start_min_free\":299000,\"min_free\":196600}},\"spiram\":{{\"total\":2097152,\"start_min_free\":2090000,\"min_free\":1000000}},\"spiram_note\":null,\"main_stack_min_free\":2500}}",
                module.json()
            )
        );
    }

    #[test]
    fn without_hooks_nothing_is_reported() {
        let mut watch = Watch::default();
        watch.feed(b"I (300) main: hello\nmspice-mem v1 internal_free=x\n");
        // A long line without newline is dropped, no growth.
        watch.feed(&[b'a'; 4096]);
        assert!(watch.line.len() <= LINE_MAX);
        let report = watch.report(None);
        assert_eq!(report.text(), "heap: not reported (firmware lacks hooks)\n");
        assert_eq!(report.json(), "{\"module\":null,\"hooks\":false}");
    }

    #[test]
    fn psram_missing_is_noted() {
        let line = "mspice-mem v1 internal_free=300000 internal_min=290000 spiram_cfg=1 spiram_total=0 spiram_free=0 spiram_min=0 main_stack_min=3000\n";
        let mut watch = Watch::default();
        watch.feed(line.as_bytes());
        let module = find_module("esp32-s3-wroom-1-n8").unwrap();
        let text = watch.report(Some(module)).text();
        assert!(
            text.contains(
                "heap: spiram none (firmware uses PSRAM, module 'esp32-s3-wroom-1-n8' has none)\n"
            ),
            "{text}"
        );
        let text = watch.report(None).text();
        assert!(
            text.contains("heap: spiram none (firmware uses PSRAM, none found)\n"),
            "{text}"
        );
        let unused = line.replace("spiram_cfg=1", "spiram_cfg=0");
        let mut watch = Watch::default();
        watch.feed(unused.as_bytes());
        assert!(
            watch
                .report(None)
                .text()
                .contains("heap: spiram not used by the firmware\n")
        );
    }
}
