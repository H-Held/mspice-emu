// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! Binary ESP-IDF partition table (`partition_table/partition-table.bin`,
//! emu#022 R3, R5): 32-byte entries, magic `AA 50`, then an MD5 entry
//! (`EB EB`) and `FF` padding.

/// One partition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Partition {
    pub label: String,
    pub kind: u8,
    pub subtype: u8,
    pub offset: u32,
    pub size: u32,
}

const APP: u8 = 0;
const FACTORY: u8 = 0;

/// All partitions; `None` if `data` has no valid entry or an entry is
/// broken.
pub fn parse(data: &[u8]) -> Option<Vec<Partition>> {
    let mut partitions = Vec::new();
    for entry in data.chunks(32) {
        match entry.get(..2)? {
            [0xAA, 0x50] => {}
            [0xEB, 0xEB] | [0xFF, 0xFF] => break,
            _ => return None,
        }
        if entry.len() < 32 {
            return None;
        }
        let word = |at: usize| {
            u32::from_le_bytes([entry[at], entry[at + 1], entry[at + 2], entry[at + 3]])
        };
        let label = &entry[12..28];
        let end = label.iter().position(|b| *b == 0).unwrap_or(label.len());
        partitions.push(Partition {
            label: String::from_utf8_lossy(&label[..end]).into_owned(),
            kind: entry[2],
            subtype: entry[3],
            offset: word(4),
            size: word(8),
        });
    }
    (!partitions.is_empty()).then_some(partitions)
}

/// The partition the bootloader starts without OTA data: `factory`, else
/// the first app partition.
pub fn app_partition(partitions: &[Partition]) -> Option<&Partition> {
    partitions
        .iter()
        .find(|p| p.kind == APP && p.subtype == FACTORY)
        .or_else(|| partitions.iter().find(|p| p.kind == APP))
}

/// Binary table of `(label, type, subtype, offset, size)` for tests.
#[cfg(test)]
pub fn build(entries: &[(&str, u8, u8, u32, u32)]) -> Vec<u8> {
    let mut data = Vec::new();
    for (label, kind, subtype, offset, size) in entries {
        data.extend_from_slice(&[0xAA, 0x50, *kind, *subtype]);
        data.extend_from_slice(&offset.to_le_bytes());
        data.extend_from_slice(&size.to_le_bytes());
        let mut name = [0u8; 16];
        name[..label.len()].copy_from_slice(label.as_bytes());
        data.extend_from_slice(&name);
        data.extend_from_slice(&[0; 4]);
    }
    data.extend_from_slice(&[0xEB; 32]);
    data.resize(0xC00, 0xFF);
    data
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_default_table() {
        let data = build(&[
            ("nvs", 1, 2, 0x9000, 0x6000),
            ("phy_init", 1, 1, 0xF000, 0x1000),
            ("factory", 0, 0, 0x10000, 0x10_0000),
        ]);
        let table = parse(&data).unwrap();
        assert_eq!(table.len(), 3);
        let app = app_partition(&table).unwrap();
        assert_eq!((app.label.as_str(), app.size), ("factory", 0x10_0000));
    }

    #[test]
    fn ota_table_uses_first_app() {
        let data = build(&[
            ("otadata", 1, 0, 0xD000, 0x2000),
            ("ota_0", 0, 0x10, 0x10000, 0x18_0000),
            ("ota_1", 0, 0x11, 0x19_0000, 0x18_0000),
        ]);
        let table = parse(&data).unwrap();
        assert_eq!(app_partition(&table).unwrap().label, "ota_0");
    }

    #[test]
    fn refuses_other_data() {
        assert_eq!(parse(b"hello"), None);
        assert_eq!(parse(&[0xFF; 64]), None);
        let mut data = build(&[("factory", 0, 0, 0x10000, 0x1000)]);
        data.truncate(20);
        assert_eq!(parse(&data), None);
        // No app partition.
        let table = parse(&build(&[("nvs", 1, 2, 0x9000, 0x6000)])).unwrap();
        assert_eq!(app_partition(&table), None);
    }
}
