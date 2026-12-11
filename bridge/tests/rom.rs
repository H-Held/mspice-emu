// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! emu#018 R10: ESP32-S3 ROM from `ESP32S3_ROM_PATH`, the QEMU build, the
//! cache or a download, always checked against the pinned SHA-256. Test
//! bytes and their hash stand in for the ROM (it is not redistributable).

// clippy.toml covers only test functions, not their helpers.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::cell::Cell;
use std::fs;
use std::path::{Path, PathBuf};

use mspice_emu_bridge::Error;
use mspice_emu_bridge::rom::{ROM_NAME, ROM_URL, RomSource, rom_dir, sha256_hex};

const BYTES: &[u8] = b"fake ESP32-S3 ROM for tests\n";

fn sha() -> String {
    sha256_hex(BYTES)
}

fn temp(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("mspice-emu-rom-{}-{tag}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn text(result: Result<PathBuf, Error>) -> String {
    match result {
        Err(error) => {
            assert_eq!(error.code(), "EMU028");
            error.to_string()
        }
        Ok(dir) => panic!("expected EMU028, got {}", dir.display()),
    }
}

/// Files in `dir` (none if it does not exist).
fn files(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn sha256_known_vectors() {
    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );
    assert_eq!(
        sha256_hex(&vec![b'a'; 1_000_000]),
        "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
    );
}

#[test]
fn env_file_is_checked_and_copied_into_the_cache() {
    let dir = temp("env");
    let rom = dir.join("my-rom.bin");
    fs::write(&rom, BYTES).unwrap();
    let cache = dir.join("cache");
    let sha = sha();
    let source = RomSource {
        env: Some(rom.clone()),
        build_dir: None,
        cache: Some(cache.clone()),
        sha256: &sha,
        download: &|_| panic!("no download with ESP32S3_ROM_PATH"),
    };
    let got = rom_dir(&source).unwrap();
    assert_eq!(got, cache.join("rom"));
    assert_eq!(fs::read(got.join(ROM_NAME)).unwrap(), BYTES);
    assert_eq!(files(&got), [ROM_NAME]);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn env_file_with_another_hash_is_rejected_and_nothing_is_copied() {
    let dir = temp("envbad");
    let rom = dir.join("my-rom.bin");
    fs::write(&rom, b"other").unwrap();
    let cache = dir.join("cache");
    let sha = sha();
    let source = RomSource {
        env: Some(rom.clone()),
        build_dir: None,
        cache: Some(cache.clone()),
        sha256: &sha,
        download: &|_| panic!("no download"),
    };
    assert_eq!(
        text(rom_dir(&source)),
        format!(
            "ESP32-S3 ROM '{ROM_NAME}' not available: '{}' has SHA-256 {}, expected {sha}; \
             copy it to '{}' or set ESP32S3_ROM_PATH",
            rom.display(),
            sha256_hex(b"other"),
            cache.join("rom").display()
        )
    );
    assert!(!cache.exists());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn build_rom_is_used_without_download() {
    let dir = temp("build");
    fs::write(dir.join(ROM_NAME), BYTES).unwrap();
    let sha = sha();
    let source = RomSource {
        env: None,
        build_dir: Some(dir.clone()),
        cache: Some(dir.join("cache")),
        sha256: &sha,
        download: &|_| panic!("no download"),
    };
    assert_eq!(rom_dir(&source).unwrap(), dir);
    assert!(!dir.join("cache").exists());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn download_goes_into_the_cache_once() {
    let dir = temp("dl");
    let cache = dir.join("cache");
    let sha = sha();
    let calls = Cell::new(0);
    let download = |file: &Path| {
        calls.set(calls.get() + 1);
        fs::write(file, BYTES).map_err(|e| e.to_string())
    };
    let source = RomSource {
        env: None,
        // QEMU build of a package: folder without the ROM.
        build_dir: Some(dir.join("share")),
        cache: Some(cache.clone()),
        sha256: &sha,
        download: &download,
    };
    assert_eq!(rom_dir(&source).unwrap(), cache.join("rom"));
    assert_eq!(rom_dir(&source).unwrap(), cache.join("rom"));
    assert_eq!(calls.get(), 1, "second start uses the cache");
    assert_eq!(files(&cache.join("rom")), [ROM_NAME]);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn wrong_download_leaves_nothing() {
    let dir = temp("dlbad");
    let cache = dir.join("cache");
    let sha = sha();
    let download = |file: &Path| fs::write(file, b"broken").map_err(|e| e.to_string());
    let source = RomSource {
        env: None,
        build_dir: None,
        cache: Some(cache.clone()),
        sha256: &sha,
        download: &download,
    };
    assert_eq!(
        text(rom_dir(&source)),
        format!(
            "ESP32-S3 ROM '{ROM_NAME}' not available: download from {ROM_URL} has SHA-256 {}, \
             expected {sha}; copy it to '{}' or set ESP32S3_ROM_PATH",
            sha256_hex(b"broken"),
            cache.join("rom").display()
        )
    );
    assert_eq!(files(&cache.join("rom")), Vec::<String>::new());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn network_error_is_named_and_leaves_nothing() {
    let dir = temp("net");
    let cache = dir.join("cache");
    let sha = sha();
    let download = |file: &Path| {
        // Interrupted: part written, then an error.
        fs::write(file, b"par").unwrap();
        Err("Could not resolve host: raw.githubusercontent.com".to_string())
    };
    let source = RomSource {
        env: None,
        build_dir: None,
        cache: Some(cache.clone()),
        sha256: &sha,
        download: &download,
    };
    assert_eq!(
        text(rom_dir(&source)),
        format!(
            "ESP32-S3 ROM '{ROM_NAME}' not available: download from {ROM_URL} failed: \
             Could not resolve host: raw.githubusercontent.com; copy it to '{}' or set \
             ESP32S3_ROM_PATH",
            cache.join("rom").display()
        )
    );
    assert_eq!(files(&cache.join("rom")), Vec::<String>::new());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn no_cache_folder_names_the_variable() {
    let sha = sha();
    let source = RomSource {
        env: None,
        build_dir: None,
        cache: None,
        sha256: &sha,
        download: &|_| panic!("no download"),
    };
    assert_eq!(
        text(rom_dir(&source)),
        format!(
            "ESP32-S3 ROM '{ROM_NAME}' not available: no cache folder (HOME or LOCALAPPDATA \
             unset); set ESP32S3_ROM_PATH"
        )
    );
}

#[test]
fn parallel_starts_end_with_one_complete_rom() {
    let dir = temp("par");
    let cache = dir.join("cache");
    let sha = sha();
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                let download = |file: &Path| {
                    // Slow writer: two halves.
                    fs::write(file, &BYTES[..10]).map_err(|e| e.to_string())?;
                    std::thread::sleep(std::time::Duration::from_millis(20));
                    fs::write(file, BYTES).map_err(|e| e.to_string())
                };
                let source = RomSource {
                    env: None,
                    build_dir: None,
                    cache: Some(cache.clone()),
                    sha256: &sha,
                    download: &download,
                };
                rom_dir(&source).unwrap();
            });
        }
    });
    assert_eq!(files(&cache.join("rom")), [ROM_NAME]);
    assert_eq!(fs::read(cache.join("rom").join(ROM_NAME)).unwrap(), BYTES);
    fs::remove_dir_all(&dir).unwrap();
}
