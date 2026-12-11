// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! Section headers of a 32-bit little-endian Xtensa ELF (emu#022 R3).

const EM_XTENSA: u16 = 94;
pub const SHT_PROGBITS: u32 = 1;
pub const SHF_ALLOC: u32 = 2;

/// One section header.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    pub name: String,
    pub kind: u32,
    pub flags: u32,
    pub address: u64,
    pub size: u64,
}

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(
        data.get(at..at.checked_add(2)?)?.try_into().ok()?,
    ))
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        data.get(at..at.checked_add(4)?)?.try_into().ok()?,
    ))
}

/// All section headers; `None` if `data` is not a little-endian ELF32 for
/// Xtensa or a header lies outside the file.
pub fn sections(data: &[u8]) -> Option<Vec<Section>> {
    if data.get(..4)? != b"\x7fELF" || data.get(4)? != &1 || data.get(5)? != &1 {
        return None;
    }
    if u16_at(data, 18)? != EM_XTENSA {
        return None;
    }
    let table = u32_at(data, 32)? as usize;
    let entry = u16_at(data, 46)? as usize;
    let count = u16_at(data, 48)? as usize;
    let names_index = u16_at(data, 50)? as usize;
    if entry < 40 {
        return None;
    }
    let header = |index: usize| -> Option<[u32; 6]> {
        let base = table.checked_add(index.checked_mul(entry)?)?;
        let mut fields = [0u32; 6];
        for (slot, field) in fields.iter_mut().enumerate() {
            *field = u32_at(data, base + slot * 4)?;
        }
        Some(fields)
    };
    // [name, type, flags, addr, offset, size]
    let names = header(names_index)?;
    let names_start = names[4] as usize;
    let names = data.get(names_start..names_start.checked_add(names[5] as usize)?)?;
    (0..count)
        .map(|index| {
            let [name, kind, flags, address, _, size] = header(index)?;
            let name = names.get(name as usize..)?;
            let end = name.iter().position(|b| *b == 0)?;
            Some(Section {
                name: String::from_utf8_lossy(&name[..end]).into_owned(),
                kind,
                flags,
                address: u64::from(address),
                size: u64::from(size),
            })
        })
        .collect()
}

/// Builds a minimal Xtensa ELF with `sections` (name, type, flags,
/// address, size) for tests.
#[cfg(test)]
pub fn build(sections: &[(&str, u32, u32, u32, u32)]) -> Vec<u8> {
    let mut names = vec![0u8];
    let mut offsets = Vec::new();
    for (name, ..) in sections.iter().copied().chain([(".shstrtab", 3, 0, 0, 0)]) {
        offsets.push(names.len() as u32);
        names.extend_from_slice(name.as_bytes());
        names.push(0);
    }
    let names_at = 52u32;
    let table = names_at + names.len() as u32;
    let mut data = vec![0u8; 52];
    data[..6].copy_from_slice(b"\x7fELF\x01\x01");
    data[18..20].copy_from_slice(&EM_XTENSA.to_le_bytes());
    data[32..36].copy_from_slice(&table.to_le_bytes());
    data[46..48].copy_from_slice(&40u16.to_le_bytes());
    data[48..50].copy_from_slice(&(sections.len() as u16 + 1).to_le_bytes());
    data[50..52].copy_from_slice(&(sections.len() as u16).to_le_bytes());
    data.extend_from_slice(&names);
    let all = sections
        .iter()
        .copied()
        .chain([(".shstrtab", 3, 0, 0, names.len() as u32)]);
    for (index, (name, kind, flags, address, size)) in all.enumerate() {
        let offset = if name == ".shstrtab" { names_at } else { 0 };
        for field in [
            offsets[index],
            kind,
            flags,
            address,
            offset,
            size,
            0,
            0,
            0,
            0,
        ] {
            data.extend_from_slice(&field.to_le_bytes());
        }
    }
    data
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_built_elf() {
        let data = build(&[(".dram0.data", SHT_PROGBITS, SHF_ALLOC, 0x3fc8_0000, 16)]);
        let sections = sections(&data).unwrap();
        assert_eq!(sections.len(), 2);
        assert_eq!(
            sections[0],
            Section {
                name: ".dram0.data".to_string(),
                kind: SHT_PROGBITS,
                flags: SHF_ALLOC,
                address: 0x3fc8_0000,
                size: 16,
            }
        );
        assert_eq!(sections[1].name, ".shstrtab");
    }

    #[test]
    fn refuses_other_files() {
        let good = build(&[]);
        assert!(sections(&good).is_some());
        assert!(sections(b"not an elf").is_none());
        let mut arm = good.clone();
        arm[18] = 40;
        assert!(sections(&arm).is_none());
        let mut big_endian = good.clone();
        big_endian[5] = 2;
        assert!(sections(&big_endian).is_none());
        // Truncated section table.
        assert!(sections(&good[..good.len() - 20]).is_none());
    }
}
