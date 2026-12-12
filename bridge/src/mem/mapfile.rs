// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! GNU ld link map (emu#022 R3): memory regions ("Memory Configuration")
//! and output sections with their input sections. Same reading rules as
//! esp-idf-size 2.4.0 (behind `idf.py size`), so the used bytes match it.

/// One `MEMORY` region of the linker script.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Region {
    pub name: String,
    pub origin: u64,
    pub length: u64,
}

/// One input section of an output section.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Input {
    pub address: u64,
    pub size: u64,
    /// `*fill*` and explicit data (`LONG` ...) after it.
    pub fill: u64,
}

/// One output section.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Output {
    pub name: String,
    pub address: u64,
    pub size: u64,
    pub inputs: Vec<Input>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct MapFile {
    pub regions: Vec<Region>,
    pub sections: Vec<Output>,
}

const EXPLICIT_BYTES: [&str; 5] = ["BYTE", "SHORT", "LONG", "QUAD", "SQUAD"];

/// `0x...` hex or decimal, as Python's `int(text, 0)`.
fn number(text: &str) -> Option<u64> {
    match text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        Some(hex) => u64::from_str_radix(hex, 16).ok(),
        None => text.parse().ok(),
    }
}

/// Drops `load address <addr>` after address and size.
fn strip_load_address(mut split: Vec<&str>) -> Vec<&str> {
    let n = split.len();
    if n >= 3 && split[n - 3] == "load" && split[n - 2] == "address" {
        split.truncate(n - 3);
    }
    split
}

/// An input section being read; `address` `None` until its second line.
struct Pending {
    address: Option<u64>,
    size: u64,
    fill: u64,
}

/// Adds `input` to `output` with esp-idf-size's corrections for repeated
/// addresses, inputs outside the output section and `*fill*` at the
/// input address. `last_size`: the size read last (output section or
/// `*fill*`), which esp-idf-size moves to the previous input there.
fn add_input(output: &mut Output, input: Pending, last_size: u64) -> Result<(), String> {
    let address = input
        .address
        .ok_or("input section without address and size")?;
    let mut input = Input {
        address,
        size: input.size,
        fill: input.fill,
    };
    let Some(last) = output.inputs.last_mut() else {
        output.inputs.push(input);
        return Ok(());
    };
    if input.address < output.address || input.address >= output.address + output.size {
        input.size = 0;
    }
    if last.address == input.address {
        last.size = 0;
    }
    if input.size == 0 && input.fill != 0 {
        if let Some(previous) = output.inputs.iter_mut().rev().find(|s| s.size != 0) {
            previous.fill += last_size;
        }
        input.fill = 0;
    }
    output.inputs.push(input);
    Ok(())
}

/// Reads the map. `Err`: reason for `EMU044`.
pub fn parse(text: &str) -> Result<MapFile, String> {
    let lines: Vec<&str> = text.lines().collect();
    let mut regions = Vec::new();
    let mut at = 0;
    let mut found = false;
    let mut header = false;
    while at < lines.len() {
        let line = lines[at];
        if line.starts_with("Linker script and memory map") {
            break;
        }
        at += 1;
        if !found {
            found = line.starts_with("Memory Configuration");
            continue;
        }
        if !header {
            header = line.starts_with("Name");
            continue;
        }
        let split: Vec<&str> = line.split_whitespace().collect();
        let (name, origin, length) = match split.as_slice() {
            [] => continue,
            [name, origin, length] | [name, origin, length, _] => (name, origin, length),
            _ => return Err(format!("unexpected memory region line {at}")),
        };
        let (Some(origin), Some(length)) = (number(origin), number(length)) else {
            return Err(format!("unexpected memory region line {at}"));
        };
        regions.push(Region {
            name: (*name).to_string(),
            origin,
            length,
        });
    }
    if !found || !header {
        return Err("no \"Memory Configuration\" section".to_string());
    }
    let sections = read_sections(&lines[at..], at)?;
    Ok(MapFile { regions, sections })
}

fn read_sections(lines: &[&str], first: usize) -> Result<Vec<Output>, String> {
    let mut outputs = Vec::new();
    let mut output: Option<(Output, bool)> = None;
    let mut input: Option<Pending> = None;
    let mut in_input = false;
    let mut found = false;
    let mut last_size = 0u64;
    for (index, raw) in lines.iter().enumerate() {
        let bad = |what: &str| format!("unexpected {what} at line {}", first + index + 1);
        if raw.starts_with("Cross Reference Table") {
            break;
        }
        if !found {
            found = raw.starts_with("Linker script and memory map");
            continue;
        }
        if let Some((section, has_address)) = output.as_mut() {
            let line = raw.trim();
            if line.is_empty() {
                if let Some(pending) = input.take() {
                    add_input(section, pending, last_size).map_err(|e| bad(&e))?;
                }
                if let Some((section, _)) = output.take() {
                    outputs.push(section);
                }
                in_input = false;
            } else if !*has_address {
                *has_address = true;
                let split = strip_load_address(line.split_whitespace().collect());
                if let [address, size] = split.as_slice()
                    && let (Some(address), Some(size)) = (number(address), number(size))
                {
                    section.address = address;
                    section.size = size;
                    last_size = size;
                }
            } else if line.starts_with('.') || line.starts_with("COMMON") {
                in_input = true;
                if let Some(pending) = input.take() {
                    add_input(section, pending, last_size).map_err(|e| bad(&e))?;
                }
                let split = split_max(line, 4);
                input = Some(match split.as_slice() {
                    [_] => Pending {
                        address: None,
                        size: 0,
                        fill: 0,
                    },
                    [_, address, size, _] => Pending {
                        address: Some(number(address).ok_or_else(|| bad("input section"))?),
                        size: number(size).ok_or_else(|| bad("input section"))?,
                        fill: 0,
                    },
                    _ => return Err(bad("input section")),
                });
            } else if in_input && let Some(pending) = input.as_mut() {
                if pending.address.is_none() {
                    let split = split_max(line, 3);
                    let [address, size, _] = split.as_slice() else {
                        return Err(bad("input section line"));
                    };
                    pending.address = Some(number(address).ok_or_else(|| bad("input section"))?);
                    pending.size = number(size).ok_or_else(|| bad("input section"))?;
                } else if line.starts_with("*fill*") {
                    let split: Vec<&str> = line.split_whitespace().collect();
                    let [_, address, size] = split.as_slice() else {
                        return Err(bad("\"*fill*\" line"));
                    };
                    let (Some(address), Some(size)) = (number(address), number(size)) else {
                        return Err(bad("\"*fill*\" line"));
                    };
                    last_size = size;
                    if pending.address == Some(address) {
                        pending.size = 0;
                    }
                    pending.fill += size;
                } else if EXPLICIT_BYTES.iter().any(|b| line.contains(b)) {
                    let split: Vec<&str> = line.split_whitespace().collect();
                    if let [_, size, kind, _] = split.as_slice()
                        && EXPLICIT_BYTES.contains(kind)
                    {
                        pending.fill += number(size).ok_or_else(|| bad("explicit data"))?;
                    }
                }
            }
        } else if raw.starts_with('.') {
            let split = strip_load_address(raw.split_whitespace().collect());
            let section = match split.as_slice() {
                [name] => (
                    Output {
                        name: (*name).to_string(),
                        address: 0,
                        size: 0,
                        inputs: Vec::new(),
                    },
                    false,
                ),
                [name, address, size] => {
                    let (Some(address), Some(size)) = (number(address), number(size)) else {
                        return Err(bad("output section"));
                    };
                    (
                        Output {
                            name: (*name).to_string(),
                            address,
                            size,
                            inputs: Vec::new(),
                        },
                        true,
                    )
                }
                _ => return Err(bad("output section")),
            };
            output = Some(section);
            input = None;
            in_input = false;
        }
    }
    if !found {
        return Err("no \"Linker script and memory map\" section".to_string());
    }
    Ok(outputs)
}

/// Python's `line.split(maxsplit=fields - 1)`: at most `fields` whitespace
/// fields, the last keeps its inner spaces (archive paths may contain
/// spaces).
fn split_max(line: &str, fields: usize) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut rest = line.trim_start();
    while !rest.is_empty() {
        if parts.len() + 1 == fields {
            parts.push(rest.trim_end());
            break;
        }
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        parts.push(&rest[..end]);
        rest = rest[end..].trim_start();
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    pub const SAMPLE: &str = "\
Archive member included to satisfy reference by file (symbol)

Memory Configuration

Name             Origin             Length             Attributes
iram0_0_seg      0x40374000         0x00057700         xr
dram0_0_seg      0x3fc88000         0x00053700         rw
*default*        0x00000000         0xffffffff

Linker script and memory map

LOAD x.obj
.iram0.vectors  0x40374000      0x404
                0x40374000                        _iram_start = ABSOLUTE (.)
 .WindowVectors.text
                0x40374000      0x16c esp-idf/xtensa/libxtensa.a(xtensa_vectors.S.obj)
 *fill*         0x4037416c       0x10
 .Level2InterruptVector.text
                0x4037417c      0x288 esp-idf/xtensa/libxtensa.a(xtensa_vectors.S.obj)

.iram0.text_end
                0x4037f6eb       0x15
                0x4037f700                        . = ALIGN (0x10)
                0x4037f700                        _iram_text_end = ABSOLUTE (.)

.dram0.data     0x3fc8f700     0x2c7f
 .data          0x3fc8f700       0x10 my dir/libmain.a(main.c.obj)
                0x3fc8f710        0x4 LONG 0x0
 .data.x        0x3fc8f714        0x8 main.c.obj

Cross Reference Table
";

    #[test]
    fn reads_regions_and_sections() {
        let map = parse(SAMPLE).unwrap();
        assert_eq!(
            map.regions
                .iter()
                .map(|r| r.name.as_str())
                .collect::<Vec<_>>(),
            ["iram0_0_seg", "dram0_0_seg", "*default*"]
        );
        assert_eq!(map.regions[0].origin, 0x4037_4000);
        assert_eq!(map.regions[0].length, 0x57700);
        let names: Vec<_> = map.sections.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, [".iram0.vectors", ".iram0.text_end", ".dram0.data"]);
        let vectors = &map.sections[0];
        assert_eq!((vectors.address, vectors.size), (0x4037_4000, 0x404));
        assert_eq!(
            vectors.inputs,
            [
                Input {
                    address: 0x4037_4000,
                    size: 0x16c,
                    fill: 0x10
                },
                Input {
                    address: 0x4037_417c,
                    size: 0x288,
                    fill: 0
                }
            ]
        );
        assert_eq!(
            (map.sections[1].size, map.sections[1].inputs.len()),
            (0x15, 0)
        );
        // Archive path with a space; LONG counts as fill.
        assert_eq!(
            map.sections[2].inputs[0],
            Input {
                address: 0x3fc8_f700,
                size: 0x10,
                fill: 4
            }
        );
    }

    #[test]
    fn refuses_other_text() {
        assert_eq!(
            parse("hello\n").unwrap_err(),
            "no \"Memory Configuration\" section"
        );
        let no_script = "Memory Configuration\n\nName Origin Length\nx 0x0 0x10\n";
        assert_eq!(
            parse(no_script).unwrap_err(),
            "no \"Linker script and memory map\" section"
        );
        let bad_region = "Memory Configuration\n\nName Origin Length\nx 0x0\n";
        assert_eq!(
            parse(bad_region).unwrap_err(),
            "unexpected memory region line 4"
        );
        let bad_input = SAMPLE.replace(
            " .data.x        0x3fc8f714        0x8 main.c.obj",
            " .data.x 0x1 main.c.obj",
        );
        assert_eq!(
            parse(&bad_input).unwrap_err(),
            "unexpected input section at line 29"
        );
    }
}
