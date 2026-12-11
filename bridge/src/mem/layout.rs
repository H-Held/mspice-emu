// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! Used bytes per memory type (emu#022 R3) with the accounting of
//! esp-idf-size 2.4.0 (`idf.py size`): linker regions are split into the
//! chip's memory types, output sections into the split regions; sections
//! without input sections (alignment only) do not count.

use std::collections::BTreeMap;

use super::elf::{SHF_ALLOC, SHT_PROGBITS, Section};
use super::mapfile::{Input, MapFile, Output};

/// A memory type of the chip (address windows from the Technical
/// Reference Manuals, as in esp-idf-size's `chip_info`).
#[derive(Debug)]
pub struct MemType {
    pub name: &'static str,
    primary: u64,
    length: u64,
    secondary: Option<u64>,
    /// Totals of flash and external RAM types are address windows, not
    /// memory for the app; they are not reported (as `idf.py size`).
    window_only: bool,
}

const fn mem(
    name: &'static str,
    primary: u64,
    length: u64,
    secondary: Option<u64>,
    window_only: bool,
) -> MemType {
    MemType {
        name,
        primary,
        length,
        secondary,
        window_only,
    }
}

/// Order matters: a region belongs to the first type whose window holds
/// its start.
pub static ESP32: &[MemType] = &[
    mem(
        "DRAM",
        0x3FFA_E000,
        17 * 0x2000 + 4 * 0x8000 + 4 * 0x4000,
        None,
        false,
    ),
    mem("IRAM", 0x4007_0000, 0x50000, None, false),
    mem("Flash Code", 0x400C_2000, 0xB3_E000, None, true),
    mem("Flash Data", 0x3F40_0000, 0x40_0000, None, true),
    mem("SPI DRAM", 0x3F80_0000, 0x40_0000, None, true),
    mem("RTC FAST", 0x3FF8_0000, 0x2000, Some(0x400C_0000), false),
    mem("RTC SLOW", 0x5000_0000, 0x2000, Some(0), false),
];

pub static ESP32S3: &[MemType] = &[
    mem("IRAM", 0x4037_0000, 0x8000, None, false),
    mem(
        "DIRAM",
        0x3FC8_8000,
        0x8000 + 6 * 0x10000,
        Some(0x4037_8000),
        false,
    ),
    mem("DRAM", 0x3FCF_0000, 0x10000, None, false),
    mem("Flash Code", 0x4200_0000, 0x200_0000, None, true),
    mem("Flash Data", 0x3C00_0000, 0x200_0000, None, true),
    mem("External RAM", 0x3C00_0000, 0x200_0000, None, true),
    mem("RTC FAST", 0x3FF8_0000, 0x2000, Some(0x600F_E000), false),
    mem("RTC SLOW", 0x5000_0000, 0x2000, Some(0), false),
];

/// Output sections routed to external RAM by name.
const EXT_RAM_TYPES: [&str; 2] = ["External RAM", "SPI DRAM"];
const EXT_RAM_SECTIONS: [&str; 2] = [".ext_ram.bss", ".ext_ram_noinit"];

/// Use of one memory type. `total`: `None` for flash and external RAM.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Usage {
    pub name: &'static str,
    pub used: u64,
    pub total: Option<u64>,
}

/// A linker region (or its part) inside one memory type.
#[derive(Clone, Debug)]
struct Split {
    origin: u64,
    length: u64,
    kind: usize,
}

fn split_regions(map: &MapFile, types: &[MemType]) -> Vec<Split> {
    let mut splits: Vec<Split> = Vec::new();
    for region in map.regions.iter().filter(|r| r.name != "*default*") {
        let mut origin = region.origin;
        let mut length = region.length;
        loop {
            let found = types.iter().enumerate().find_map(|(kind, t)| {
                [Some(t.primary), t.secondary]
                    .into_iter()
                    .flatten()
                    .find(|base| *base <= origin && origin < base + t.length)
                    .map(|base| (kind, base))
            });
            if let Some((kind, base)) = found {
                let used = length.min(types[kind].length - (origin - base));
                splits.push(Split {
                    origin,
                    length: used,
                    kind,
                });
                origin += used;
                length -= used;
            } else {
                // A zero size reservation at the end of a known region.
                let end = origin + length;
                match splits.iter().find(|s| s.origin + s.length == end) {
                    Some(owner) => {
                        let kind = owner.kind;
                        splits.push(Split {
                            origin,
                            length,
                            kind,
                        });
                    }
                    None => break,
                }
            }
            if length == 0 {
                break;
            }
        }
    }
    splits
}

/// Sections that occupy memory: non-empty, not a gap (`dummy`,
/// `reserved_for_iram`, `noload`), `SHF_ALLOC` in the ELF.
fn filter_sections(map: &MapFile, elf: &[Section]) -> Vec<Output> {
    map.sections
        .iter()
        .filter(|s| s.size != 0)
        .filter(|s| {
            !(s.name.ends_with("dummy")
                || s.name.ends_with("reserved_for_iram")
                || s.name.ends_with("noload"))
        })
        .filter(|s| {
            elf.iter()
                .any(|e| e.name == s.name && e.size != 0 && e.flags & SHF_ALLOC != 0)
        })
        .map(|s| Output {
            inputs: s.inputs.iter().filter(|i| i.size != 0).cloned().collect(),
            ..s.clone()
        })
        .collect()
}

/// Splits sections at the ends of the split regions they cross.
fn split_sections(mut sections: Vec<Output>, regions: &[Split]) -> Vec<Output> {
    let mut out = Vec::new();
    while let Some(section) = sections.pop() {
        let region = regions
            .iter()
            .find(|r| section.address >= r.origin && section.address < r.origin + r.length);
        let Some(region) = region else {
            out.push(section);
            continue;
        };
        let end = region.origin + region.length;
        if section.address + section.size <= end {
            out.push(section);
            continue;
        }
        let first_size = end - section.address;
        let mut first = Output {
            name: section.name.clone(),
            address: section.address,
            size: first_size,
            inputs: Vec::new(),
        };
        let mut second = Output {
            name: section.name.clone(),
            address: end,
            size: section.size - first_size,
            inputs: Vec::new(),
        };
        for input in &section.inputs {
            if input.address + input.size + input.fill <= end {
                first.inputs.push(input.clone());
            } else if input.address > end {
                second.inputs.push(input.clone());
            } else {
                let size1 = end.saturating_sub(input.address).min(input.size);
                let fill1 = end.saturating_sub(input.address + size1);
                first.inputs.push(Input {
                    address: input.address,
                    size: size1,
                    fill: fill1,
                });
                second.inputs.push(Input {
                    address: end,
                    size: input.size - size1,
                    fill: input.fill.saturating_sub(fill1),
                });
            }
        }
        out.push(first);
        sections.push(second);
    }
    out
}

/// Bytes covered by the regions of one type; a region seen again through
/// the secondary address (same memory) counts once.
fn type_size(t: &MemType, regions: &[&Split]) -> u64 {
    let offset = t.secondary.map_or(0, |s| t.primary.abs_diff(s));
    let mut counted: Vec<&Split> = Vec::new();
    for region in regions {
        let alias = offset != 0
            && counted
                .iter()
                .any(|c| c.origin.abs_diff(region.origin) == offset && c.length == region.length);
        if !alias {
            counted.push(region);
        }
    }
    counted.sort_by_key(|r| r.origin);
    let mut size = 0;
    let mut covered: Option<u64> = None;
    for region in counted {
        let (mut start, mut end) = (region.origin, region.origin + region.length);
        if let Some(covered) = covered {
            start = start.max(covered);
            end = end.max(covered);
        }
        size += end - start;
        covered = Some(end);
    }
    size
}

/// Result of [`usage`]. `unplaced`: sections outside every memory type
/// of the chip (firmware for another chip).
#[derive(Debug)]
pub struct Layout {
    pub usage: Vec<Usage>,
    pub unplaced: Vec<String>,
}

/// Used bytes per memory type of `types`. Types without use are left out
/// (as `idf.py size`).
pub fn usage(map: &MapFile, elf: &[Section], types: &[MemType]) -> Layout {
    let regions = split_regions(map, types);
    let sections = split_sections(filter_sections(map, elf), &regions);
    // Per type: section name -> (size, has inputs); a later part with the
    // same name replaces an earlier one, as in esp-idf-size.
    let mut placed: Vec<BTreeMap<String, (u64, bool)>> = vec![BTreeMap::new(); types.len()];
    let mut unplaced = Vec::new();
    let mut sorted: Vec<&Split> = regions.iter().collect();
    sorted.sort_by_key(|r| r.origin);
    let ext_ram = types.iter().position(|t| EXT_RAM_TYPES.contains(&t.name));
    for section in &sections {
        let has_inputs = !section.inputs.is_empty();
        if let Some(ext) = ext_ram
            && EXT_RAM_SECTIONS.iter().any(|p| section.name.starts_with(p))
        {
            placed[ext].insert(section.name.clone(), (section.size, has_inputs));
            continue;
        }
        let mut previous: Option<&Split> = None;
        let mut target = None;
        for region in &sorted {
            if region.origin <= section.address && section.address < region.origin + region.length {
                target = Some((region.kind, section.name.clone()));
                break;
            }
            if region.origin > section.address
                && let Some(previous) = previous
            {
                target = Some((previous.kind, format!("{}_overflow", section.name)));
                break;
            }
            previous = Some(region);
        }
        match target {
            Some((kind, name)) => {
                placed[kind].insert(name, (section.size, has_inputs));
            }
            None => unplaced.push(section.name.clone()),
        }
    }
    let usage = types
        .iter()
        .enumerate()
        .filter_map(|(kind, t)| {
            let used: u64 = placed[kind]
                .values()
                .filter(|(_, has_inputs)| *has_inputs)
                .map(|(size, _)| size)
                .sum();
            let own: Vec<&Split> = regions.iter().filter(|r| r.kind == kind).collect();
            (used != 0).then(|| Usage {
                name: t.name,
                used,
                total: (!t.window_only).then(|| type_size(t, &own)),
            })
        })
        .collect();
    Layout { usage, unplaced }
}

/// `Total image size` of `idf.py size`: all loaded (`PROGBITS`)
/// sections with `SHF_ALLOC`.
pub fn image_size(elf: &[Section]) -> u64 {
    elf.iter()
        .filter(|s| s.size != 0 && s.flags & SHF_ALLOC != 0 && s.kind == SHT_PROGBITS)
        .map(|s| s.size)
        .sum()
}

#[cfg(test)]
mod tests {
    use super::super::mapfile::{Region, parse};
    use super::*;

    fn section(name: &str, kind: u32, address: u64, size: u64) -> Section {
        Section {
            name: name.to_string(),
            kind,
            flags: SHF_ALLOC,
            address,
            size,
        }
    }

    fn input(address: u64, size: u64) -> Input {
        Input {
            address,
            size,
            fill: 0,
        }
    }

    #[test]
    fn splits_iram_text_into_iram_and_diram() {
        // ESP32-S3: .iram0.text crosses 0x40378000, the start of DIRAM's
        // instruction bus window; .dram0.data in DIRAM's data window.
        let map = MapFile {
            regions: vec![
                Region {
                    name: "iram0_0_seg".to_string(),
                    origin: 0x4037_4000,
                    length: 0x57700,
                },
                Region {
                    name: "dram0_0_seg".to_string(),
                    origin: 0x3FC8_8000,
                    length: 0x53700,
                },
            ],
            sections: vec![
                Output {
                    name: ".iram0.text".to_string(),
                    address: 0x4037_7000,
                    size: 0x2000,
                    inputs: vec![input(0x4037_7000, 0x800), input(0x4037_7f00, 0x1100)],
                },
                Output {
                    name: ".dram0.data".to_string(),
                    address: 0x3FC9_0000,
                    size: 0x100,
                    inputs: vec![input(0x3FC9_0000, 0x100)],
                },
                Output {
                    name: ".dram0.dummy".to_string(),
                    address: 0x3FC8_8000,
                    size: 0x7000,
                    inputs: vec![],
                },
                Output {
                    name: ".iram0.text_end".to_string(),
                    address: 0x4037_9000,
                    size: 0x15,
                    inputs: vec![],
                },
            ],
        };
        let elf = [
            section(".iram0.text", SHT_PROGBITS, 0x4037_7000, 0x2000),
            section(".dram0.data", SHT_PROGBITS, 0x3FC9_0000, 0x100),
            section(".dram0.dummy", 8, 0x3FC8_8000, 0x7000),
            section(".iram0.text_end", 8, 0x4037_9000, 0x15),
        ];
        let layout = usage(&map, &elf, ESP32S3);
        assert!(layout.unplaced.is_empty());
        assert_eq!(
            layout.usage,
            [
                Usage {
                    name: "IRAM",
                    used: 0x1000,
                    total: Some(0x4000)
                },
                Usage {
                    name: "DIRAM",
                    used: 0x1100,
                    // iram0_0_seg's DIRAM part (instruction bus) is the
                    // same memory as dram0_0_seg: counted once.
                    total: Some(0x53700)
                },
            ]
        );
        assert_eq!(image_size(&elf), 0x2100);
    }

    #[test]
    fn firmware_for_other_chip_is_unplaced() {
        // Negative: an ESP32 data address has no ESP32-S3 memory type.
        let map = parse(
            "Memory Configuration\n\nName Origin Length\n\
             dram0_0_seg 0x3ffb0000 0x2c200 rw\n\n\
             Linker script and memory map\n\n\
             .dram0.data     0x3ffb0000       0x10\n \
             .data 0x3ffb0000 0x10 a.o\n\n",
        )
        .unwrap();
        let elf = [section(".dram0.data", SHT_PROGBITS, 0x3FFB_0000, 0x10)];
        let layout = usage(&map, &elf, ESP32S3);
        assert_eq!(layout.unplaced, [".dram0.data"]);
        assert!(layout.usage.is_empty());
        let layout = usage(&map, &elf, ESP32);
        assert!(layout.unplaced.is_empty());
        assert_eq!(
            layout.usage,
            [Usage {
                name: "DRAM",
                used: 0x10,
                total: Some(0x2c200)
            }]
        );
    }
}
