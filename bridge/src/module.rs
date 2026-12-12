// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! ESP32 and ESP32-S3 module variants (emu#022 R1): memory sizes per
//! module from `bridge/data/esp32-modules.txt`, built into the program.

use std::sync::OnceLock;

use crate::Error;

const DATA: &str = include_str!("../data/esp32-modules.txt");

/// External RAM interface of a module.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PsramMode {
    None,
    Quad,
    Octal,
}

impl PsramMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Quad => "quad",
            Self::Octal => "octal",
        }
    }
}

/// One module variant. Sizes in KiB (SRAM, RTC) and MiB (PSRAM, flash).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Module {
    pub name: String,
    /// Target id: `esp32` or `esp32s3`.
    pub chip: &'static str,
    pub sram_kib: u32,
    pub rtc_fast_kib: u32,
    pub rtc_slow_kib: u32,
    pub psram_mib: u32,
    pub psram_mode: PsramMode,
    pub flash_mib: u32,
}

impl Module {
    pub const fn flash_bytes(&self) -> u64 {
        (self.flash_mib as u64) << 20
    }

    /// PSRAM size QEMU emulates: the ESP32 machine has at most 4 MiB (the
    /// ESP32 maps only 4 MiB; the rest is reachable by himem bank
    /// switching, which QEMU does not model).
    pub fn emulated_psram_mib(&self) -> u32 {
        if self.chip == "esp32" {
            self.psram_mib.min(4)
        } else {
            self.psram_mib
        }
    }

    /// One JSON object (`modules --json`).
    pub fn json(&self) -> String {
        format!(
            "{{\"name\":\"{}\",\"chip\":\"{}\",\"sram_kib\":{},\"rtc_fast_kib\":{},\"rtc_slow_kib\":{},\"psram_mib\":{},\"psram_mode\":\"{}\",\"flash_mib\":{}}}",
            self.name,
            self.chip,
            self.sram_kib,
            self.rtc_fast_kib,
            self.rtc_slow_kib,
            self.psram_mib,
            self.psram_mode.as_str(),
            self.flash_mib
        )
    }
}

/// Reads the module table: `# ...` comments, blank lines, then 8 columns.
/// `Err`: line number and reason.
pub fn parse_modules(text: &str) -> Result<Vec<Module>, String> {
    let mut modules: Vec<Module> = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let bad = |reason: &str| format!("line {}: {reason}", index + 1);
        let fields: Vec<&str> = line.split_whitespace().collect();
        let [name, chip, sram, fast, slow, psram, mode, flash] = fields.as_slice() else {
            return Err(bad("expected 8 columns"));
        };
        let number = |text: &str| text.parse::<u32>().map_err(|_| bad("invalid number"));
        let chip = match *chip {
            "esp32" => "esp32",
            "esp32s3" => "esp32s3",
            _ => return Err(bad("chip must be esp32 or esp32s3")),
        };
        let psram_mode = match *mode {
            "none" => PsramMode::None,
            "quad" => PsramMode::Quad,
            "octal" => PsramMode::Octal,
            _ => return Err(bad("psram_mode must be none, quad or octal")),
        };
        let module = Module {
            name: (*name).to_string(),
            chip,
            sram_kib: number(sram)?,
            rtc_fast_kib: number(fast)?,
            rtc_slow_kib: number(slow)?,
            psram_mib: number(psram)?,
            psram_mode,
            flash_mib: number(flash)?,
        };
        if ![4, 8, 16].contains(&module.flash_mib) {
            return Err(bad("flash_mib must be 4, 8 or 16"));
        }
        let psram_ok = match psram_mode {
            PsramMode::None => module.psram_mib == 0,
            PsramMode::Quad => [2, 8].contains(&module.psram_mib),
            PsramMode::Octal => module.psram_mib == 8 && chip == "esp32s3",
        };
        if !psram_ok {
            return Err(bad("psram_mib and psram_mode do not match the chip"));
        }
        if modules.iter().any(|other| other.name == module.name) {
            return Err(bad("duplicate name"));
        }
        modules.push(module);
    }
    Ok(modules)
}

/// All modules of `bridge/data/esp32-modules.txt`. A test checks that the
/// file parses; an invalid built-in file would give an empty list.
pub fn modules() -> &'static [Module] {
    static MODULES: OnceLock<Vec<Module>> = OnceLock::new();
    MODULES.get_or_init(|| parse_modules(DATA).unwrap_or_default())
}

/// `EMU041` for an unknown name.
pub fn find_module(name: &str) -> Result<&'static Module, Error> {
    modules()
        .iter()
        .find(|module| module.name == name)
        .ok_or_else(|| Error::UnknownModule {
            name: name.to_string(),
        })
}

/// `EMU042` when `module` is not for target `target`.
pub fn check_module_target(module: &Module, target: &str) -> Result<(), Error> {
    if module.chip == target {
        return Ok(());
    }
    Err(Error::ModuleTarget {
        module: module.name.clone(),
        chip: module.chip,
        target: target.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_table_parses_with_both_chips() {
        // R1: every line valid; both chips, all flash sizes, PSRAM 0, 2, 8.
        let modules = parse_modules(DATA).unwrap();
        assert_eq!(modules.len(), super::modules().len());
        for chip in ["esp32", "esp32s3"] {
            let of_chip: Vec<_> = modules.iter().filter(|m| m.chip == chip).collect();
            for flash in [4, 8, 16] {
                assert!(
                    of_chip.iter().any(|m| m.flash_mib == flash),
                    "{chip} {flash}"
                );
            }
            for psram in [0, 2, 8] {
                assert!(
                    of_chip.iter().any(|m| m.psram_mib == psram),
                    "{chip} {psram}"
                );
            }
        }
        let s3 = find_module("esp32-s3-wroom-1-n8r8").unwrap();
        assert_eq!((s3.sram_kib, s3.rtc_fast_kib, s3.rtc_slow_kib), (512, 8, 8));
        assert_eq!(
            (s3.psram_mode, s3.flash_bytes()),
            (PsramMode::Octal, 8 << 20)
        );
        let wrover = find_module("esp32-wrover-e-n4r8").unwrap();
        assert_eq!((wrover.sram_kib, wrover.psram_mib), (520, 8));
        assert_eq!(wrover.emulated_psram_mib(), 4);
        assert_eq!(s3.emulated_psram_mib(), 8);
    }

    #[test]
    fn unknown_module_is_emu041() {
        let error = find_module("nope").unwrap_err();
        assert_eq!(error.code(), "EMU041");
        assert_eq!(
            error.to_string(),
            "unknown module 'nope'; see 'mspice-emu modules'"
        );
        // Names are exact: no case folding.
        assert_eq!(
            find_module("ESP32-S3-WROOM-1-N8").unwrap_err().code(),
            "EMU041"
        );
    }

    #[test]
    fn module_for_other_chip_is_emu042() {
        let module = find_module("esp32-wroom-32e-n4").unwrap();
        assert!(check_module_target(module, "esp32").is_ok());
        let error = check_module_target(module, "esp32s3").unwrap_err();
        assert_eq!(error.code(), "EMU042");
        assert_eq!(
            error.to_string(),
            "module 'esp32-wroom-32e-n4' is for esp32, not for target 'esp32s3'"
        );
    }

    #[test]
    fn invalid_tables_are_refused() {
        let cases = [
            ("a esp32 520 8 8 0 none", "line 1: expected 8 columns"),
            (
                "a esp32c3 520 8 8 0 none 4",
                "line 1: chip must be esp32 or esp32s3",
            ),
            ("a esp32 x 8 8 0 none 4", "line 1: invalid number"),
            (
                "a esp32 520 8 8 0 none 2",
                "line 1: flash_mib must be 4, 8 or 16",
            ),
            (
                "a esp32 520 8 8 2 hex 4",
                "line 1: psram_mode must be none, quad or octal",
            ),
            (
                "a esp32 520 8 8 8 octal 4",
                "line 1: psram_mib and psram_mode do not match the chip",
            ),
            (
                "a esp32s3 512 8 8 2 none 4",
                "line 1: psram_mib and psram_mode do not match the chip",
            ),
            (
                "# c\na esp32 520 8 8 0 none 4\na esp32 520 8 8 0 none 8",
                "line 3: duplicate name",
            ),
        ];
        for (text, reason) in cases {
            assert_eq!(parse_modules(text).unwrap_err(), reason, "{text}");
        }
    }
}
