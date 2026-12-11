// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! Memory of ESP32 and ESP32-S3 firmware (emu#022): static report from
//! ELF, link map and partition table (`mspice-emu mem`, R3, R5) and the
//! runtime report from the firmware's `mspice_mem` lines (R4).

mod elf;
mod layout;
mod mapfile;
mod partition;
mod runtime;

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use crate::Error;
use crate::module::Module;

pub use layout::Usage;
pub use runtime::{MARKER, RunReport, Watch};

/// Files of `mspice-emu mem`. `None`: next to the ELF as ESP-IDF writes
/// them (`<name>.map`, `partition_table/partition-table.bin`,
/// `<name>.bin`).
#[derive(Debug, Default)]
pub struct Inputs<'a> {
    pub map: Option<&'a Path>,
    pub partitions: Option<&'a Path>,
}

/// The app partition and the app image in it.
#[derive(Debug, PartialEq, Eq)]
pub struct App {
    pub partition: String,
    pub capacity: u64,
    pub image: u64,
    /// File name of the `.bin`, or `None`: size from the ELF sections.
    pub image_file: Option<String>,
}

/// Result of [`static_report`].
#[derive(Debug)]
pub struct StaticReport {
    pub module: &'static Module,
    pub regions: Vec<Usage>,
    pub app: App,
}

fn json_string(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if u32::from(c) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn optional(value: Option<u64>) -> String {
    value.map_or_else(|| "null".to_string(), |v| v.to_string())
}

/// `module <name>: <chip>, SRAM ..., flash ...` (also in the runtime
/// report).
pub fn module_line(module: &Module) -> String {
    let psram = match module.psram_mib {
        0 => "no PSRAM".to_string(),
        mib => format!("PSRAM {mib} MiB {}", module.psram_mode.as_str()),
    };
    format!(
        "module {}: {}, SRAM {} KiB, RTC FAST {} KiB, RTC SLOW {} KiB, {psram}, flash {} MiB",
        module.name,
        module.chip,
        module.sram_kib,
        module.rtc_fast_kib,
        module.rtc_slow_kib,
        module.flash_mib
    )
}

impl StaticReport {
    /// Table for people.
    pub fn text(&self) -> String {
        let mut rows: Vec<[String; 4]> = vec![[
            "region".to_string(),
            "used".to_string(),
            "free".to_string(),
            "total".to_string(),
        ]];
        for usage in &self.regions {
            let (free, total) = usage.total.map_or_else(
                || ("-".to_string(), "-".to_string()),
                |total| {
                    (
                        total.saturating_sub(usage.used).to_string(),
                        total.to_string(),
                    )
                },
            );
            rows.push([usage.name.to_string(), usage.used.to_string(), free, total]);
        }
        let app = &self.app;
        rows.push([
            format!("app '{}'", app.partition),
            app.image.to_string(),
            (app.capacity - app.image).to_string(),
            app.capacity.to_string(),
        ]);
        let width = |column: usize| rows.iter().map(|r| r[column].len()).max().unwrap_or(0);
        let widths = [width(0), width(1), width(2), width(3)];
        let mut out = module_line(self.module);
        out.push('\n');
        for row in &rows {
            let _ = writeln!(
                out,
                "{:<w0$}  {:>w1$}  {:>w2$}  {:>w3$}",
                row[0],
                row[1],
                row[2],
                row[3],
                w0 = widths[0],
                w1 = widths[1],
                w2 = widths[2],
                w3 = widths[3]
            );
        }
        let source = app.image_file.as_ref().map_or_else(
            || "sum of the loaded ELF sections; no .bin next to the ELF".to_string(),
            |file| file.clone(),
        );
        let _ = writeln!(out, "app image size from {source}");
        out
    }

    /// One JSON object.
    pub fn json(&self) -> String {
        let regions: Vec<String> = self
            .regions
            .iter()
            .map(|u| {
                format!(
                    "{{\"name\":{},\"used\":{},\"free\":{},\"total\":{}}}",
                    json_string(u.name),
                    u.used,
                    optional(u.total.map(|t| t.saturating_sub(u.used))),
                    optional(u.total)
                )
            })
            .collect();
        let app = &self.app;
        format!(
            "{{\"module\":{},\"regions\":[{}],\"app\":{{\"partition\":{},\"used\":{},\"free\":{},\"total\":{},\"image_file\":{}}}}}",
            self.module.json(),
            regions.join(","),
            json_string(&app.partition),
            app.image,
            app.capacity - app.image,
            app.capacity,
            app.image_file
                .as_deref()
                .map_or_else(|| "null".to_string(), json_string)
        )
    }
}

/// `elf` with another extension, or a file in the ELF's folder.
fn beside(elf: &Path, extension: &str) -> PathBuf {
    elf.with_extension(extension)
}

/// Static memory report of `elf` for `module` (emu#022 R3). Errors:
/// `EMU011` (not an Xtensa ELF, or not for the module's chip), `EMU044`
/// (link map or partition table), `EMU040` (app does not fit, R5).
pub fn static_report(
    elf: &Path,
    module: &'static Module,
    inputs: &Inputs<'_>,
) -> Result<StaticReport, Error> {
    let shown = elf.display().to_string();
    let not_elf = || Error::Firmware {
        text: format!("firmware '{shown}' not found or not an Xtensa ELF"),
    };
    let data = std::fs::read(elf).map_err(|_| not_elf())?;
    let sections = elf::sections(&data).ok_or_else(not_elf)?;

    let map_path = inputs
        .map
        .map_or_else(|| beside(elf, "map"), Path::to_path_buf);
    let map_shown = map_path.display().to_string();
    let map_text = std::fs::read(&map_path).map_err(|_| Error::BuildFile {
        text: format!("link map '{map_shown}' not found; give it with '--map <file>'"),
    })?;
    let map =
        mapfile::parse(&String::from_utf8_lossy(&map_text)).map_err(|reason| Error::BuildFile {
            text: format!("link map '{map_shown}' is not a GNU ld map file: {reason}"),
        })?;

    let types = if module.chip == "esp32" {
        layout::ESP32
    } else {
        layout::ESP32S3
    };
    let layout = layout::usage(&map, &sections, types);
    if !layout.unplaced.is_empty() || layout.usage.is_empty() {
        return Err(Error::Firmware {
            text: format!("firmware '{shown}' is not for {}", module.chip),
        });
    }

    let table_path = inputs.partitions.map_or_else(
        || {
            elf.parent()
                .unwrap_or(Path::new(""))
                .join("partition_table")
                .join("partition-table.bin")
        },
        Path::to_path_buf,
    );
    let table_shown = table_path.display().to_string();
    let table = std::fs::read(&table_path).map_err(|_| Error::BuildFile {
        text: format!(
            "partition table '{table_shown}' not found; give it with '--partitions <file>'"
        ),
    })?;
    let table = partition::parse(&table).ok_or_else(|| Error::BuildFile {
        text: format!("partition table '{table_shown}' is not a binary ESP-IDF partition table"),
    })?;
    let app_partition = partition::app_partition(&table).ok_or_else(|| Error::BuildFile {
        text: format!("partition table '{table_shown}' has no app partition"),
    })?;

    let bin = beside(elf, "bin");
    let (image, image_file) = match std::fs::metadata(&bin) {
        Ok(meta) if meta.is_file() => (
            meta.len(),
            bin.file_name().map(|n| n.to_string_lossy().into_owned()),
        ),
        _ => (layout::image_size(&sections), None),
    };
    let capacity = u64::from(app_partition.size);
    if image > capacity {
        return Err(Error::AppTooLarge {
            size: image,
            partition: app_partition.label.clone(),
            capacity,
        });
    }
    Ok(StaticReport {
        module,
        regions: layout.usage,
        app: App {
            partition: app_partition.label.clone(),
            capacity,
            image,
            image_file,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::module::find_module;

    /// Build folder with an ESP32-S3 ELF, map and partition table, and
    /// optionally `app.bin` of `bin` bytes.
    fn build_dir(name: &str, factory: u32, bin: Option<usize>) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("mspice-emu-mem-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("partition_table")).unwrap();
        let elf = elf::build(&[
            (
                ".iram0.text",
                elf::SHT_PROGBITS,
                elf::SHF_ALLOC,
                0x4037_4000,
                0x100,
            ),
            (".dram0.bss", 8, elf::SHF_ALLOC, 0x3FC9_0000, 0x40),
            (
                ".flash.text",
                elf::SHT_PROGBITS,
                elf::SHF_ALLOC,
                0x4200_0020,
                0x200,
            ),
        ]);
        std::fs::write(dir.join("app.elf"), elf).unwrap();
        let map = "Memory Configuration\n\nName Origin Length Attributes\n\
            iram0_0_seg 0x40374000 0x57700 xr\n\
            iram0_2_seg 0x42000020 0x7fffe0 xr\n\
            dram0_0_seg 0x3fc88000 0x53700 rw\n\
            *default* 0x0 0xffffffff\n\n\
            Linker script and memory map\n\n\
            .iram0.text     0x40374000      0x100\n \
            .text 0x40374000 0x100 a.o\n\n\
            .dram0.bss      0x3fc90000       0x40\n \
            .bss 0x3fc90000 0x40 a.o\n\n\
            .flash.text     0x42000020      0x200\n \
            .text 0x42000020 0x200 a.o\n\n";
        std::fs::write(dir.join("app.map"), map).unwrap();
        let table = partition::build(&[
            ("nvs", 1, 2, 0x9000, 0x6000),
            ("factory", 0, 0, 0x10000, factory),
        ]);
        std::fs::write(dir.join("partition_table/partition-table.bin"), table).unwrap();
        if let Some(size) = bin {
            std::fs::write(dir.join("app.bin"), vec![0u8; size]).unwrap();
        }
        dir
    }

    fn module() -> &'static Module {
        find_module("esp32-s3-wroom-1-n8r2").unwrap()
    }

    #[test]
    fn reports_regions_and_app() {
        // R3, R5 positive: 200 KiB app in a 1 MiB partition.
        let dir = build_dir("ok", 0x10_0000, Some(200 * 1024));
        let report = static_report(&dir.join("app.elf"), module(), &Inputs::default()).unwrap();
        assert_eq!(
            report.regions,
            [
                Usage {
                    name: "IRAM",
                    used: 0x100,
                    total: Some(0x4000)
                },
                Usage {
                    name: "DIRAM",
                    used: 0x40,
                    total: Some(0x53700)
                },
                Usage {
                    name: "Flash Code",
                    used: 0x200,
                    total: None
                },
            ]
        );
        assert_eq!(
            report.app,
            App {
                partition: "factory".to_string(),
                capacity: 0x10_0000,
                image: 204_800,
                image_file: Some("app.bin".to_string()),
            }
        );
        assert_eq!(
            report.text(),
            "module esp32-s3-wroom-1-n8r2: esp32s3, SRAM 512 KiB, RTC FAST 8 KiB, RTC SLOW 8 KiB, PSRAM 2 MiB quad, flash 8 MiB\n\
             region           used    free    total\n\
             IRAM              256   16128    16384\n\
             DIRAM              64  341696   341760\n\
             Flash Code        512       -        -\n\
             app 'factory'  204800  843776  1048576\n\
             app image size from app.bin\n"
        );
        assert_eq!(
            report.json(),
            format!(
                "{{\"module\":{},\"regions\":[{{\"name\":\"IRAM\",\"used\":256,\"free\":16128,\"total\":16384}},{{\"name\":\"DIRAM\",\"used\":64,\"free\":341696,\"total\":341760}},{{\"name\":\"Flash Code\",\"used\":512,\"free\":null,\"total\":null}}],\"app\":{{\"partition\":\"factory\",\"used\":204800,\"free\":843776,\"total\":1048576,\"image_file\":\"app.bin\"}}}}",
                module().json()
            )
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn app_larger_than_partition_is_emu040() {
        // R5 negative: 200 KiB app, 64 KiB partition.
        let dir = build_dir("big", 0x10000, Some(200 * 1024));
        let error = static_report(&dir.join("app.elf"), module(), &Inputs::default()).unwrap_err();
        assert_eq!(error.code(), "EMU040");
        assert_eq!(
            error.to_string(),
            "app image 204800 bytes does not fit partition 'factory' of 65536 bytes"
        );
        // Without the .bin: the loaded ELF sections (0x100 + 0x200 bytes).
        std::fs::remove_file(dir.join("app.bin")).unwrap();
        let report = static_report(&dir.join("app.elf"), module(), &Inputs::default()).unwrap();
        assert_eq!((report.app.image, report.app.image_file), (0x300, None));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn input_errors() {
        let dir = build_dir("err", 0x10_0000, None);
        let elf = dir.join("app.elf");
        let check =
            |path: &Path, inputs: &Inputs<'_>, module: &'static Module, code, text: String| {
                let error = static_report(path, module, inputs).unwrap_err();
                assert_eq!((error.code(), error.to_string()), (code, text));
            };
        let map = dir.join("app.map");
        // C9: not an ELF.
        check(
            &map,
            &Inputs::default(),
            module(),
            "EMU011",
            format!(
                "firmware '{}' not found or not an Xtensa ELF",
                map.display()
            ),
        );
        // ESP32-S3 firmware with an ESP32 module.
        check(
            &elf,
            &Inputs::default(),
            find_module("esp32-wroom-32e-n4").unwrap(),
            "EMU011",
            format!("firmware '{}' is not for esp32", elf.display()),
        );
        let missing = dir.join("none.map");
        check(
            &elf,
            &Inputs {
                map: Some(&missing),
                partitions: None,
            },
            module(),
            "EMU044",
            format!(
                "link map '{}' not found; give it with '--map <file>'",
                missing.display()
            ),
        );
        check(
            &elf,
            &Inputs {
                map: Some(&elf),
                partitions: None,
            },
            module(),
            "EMU044",
            format!(
                "link map '{}' is not a GNU ld map file: no \"Memory Configuration\" section",
                elf.display()
            ),
        );
        check(
            &elf,
            &Inputs {
                map: None,
                partitions: Some(&map),
            },
            module(),
            "EMU044",
            format!(
                "partition table '{}' is not a binary ESP-IDF partition table",
                map.display()
            ),
        );
        let table = dir.join("partition_table").join("partition-table.bin");
        std::fs::remove_file(&table).unwrap();
        check(
            &elf,
            &Inputs::default(),
            module(),
            "EMU044",
            format!(
                "partition table '{}' not found; give it with '--partitions <file>'",
                table.display()
            ),
        );
        std::fs::write(&table, partition::build(&[("nvs", 1, 2, 0x9000, 0x6000)])).unwrap();
        check(
            &elf,
            &Inputs::default(),
            module(),
            "EMU044",
            format!("partition table '{}' has no app partition", table.display()),
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
