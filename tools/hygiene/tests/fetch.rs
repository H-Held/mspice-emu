// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! Tests of `scripts/fetch.sh` with `file://` URLs. Unix only: on Windows
//! `scripts/fetch.ps1` is the tool.

#![cfg(unix)]
// clippy.toml covers only test functions, not their helpers.
#![allow(clippy::unwrap_used)]

mod common;

use std::path::{Path, PathBuf};

use common::{TempDir, outcome, run_in};

fn script() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/fetch.sh")
}

/// Runs `sh scripts/fetch.sh <args>` in `cwd`; returns exit code, stdout,
/// stderr.
fn fetch(cwd: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    let script = script();
    let mut all = vec![script.to_str().unwrap()];
    all.extend_from_slice(args);
    outcome(run_in(Path::new("sh"), &all, cwd))
}

/// SHA-256 of "hello".
const HELLO_SHA: &str = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";

fn source(dir: &TempDir) -> String {
    let file = dir.file("src/src.txt", "hello");
    format!("file://{}", file.display())
}

#[test]
fn downloads_once_with_pinned_hash() {
    let dir = TempDir::new("fetch-ok");
    let url = source(&dir);
    let work = dir.path().join("work");
    std::fs::create_dir(&work).unwrap();

    let first = fetch(&work, &[&url, HELLO_SHA, "downloads/t.txt"]);
    assert_eq!(
        first,
        (
            Some(0),
            "fetch: downloads/t.txt downloaded\n".to_string(),
            String::new()
        )
    );
    assert_eq!(
        std::fs::read(work.join("downloads/t.txt")).unwrap(),
        b"hello"
    );

    let second = fetch(&work, &[&url, HELLO_SHA, "downloads/t.txt"]);
    assert_eq!(
        second,
        (
            Some(0),
            "fetch: downloads/t.txt already present\n".to_string(),
            String::new()
        )
    );
    let nested = fetch(&work, &[&url, HELLO_SHA, "downloads/a/b/t.txt"]);
    assert_eq!(nested.0, Some(0));
    assert!(!work.join("downloads/t.txt.part").exists());
}

#[test]
fn rejects_wrong_hash_url_destination_and_usage() {
    let dir = TempDir::new("fetch-bad");
    let url = source(&dir);
    let work = dir.path().join("work");
    std::fs::create_dir(&work).unwrap();
    let zeros = "0".repeat(64);
    let missing = format!("file://{}", dir.path().join("none").display());

    let (code, stdout, stderr) = fetch(&work, &[&url, &zeros, "downloads/t2.txt"]);
    assert_eq!(
        stderr,
        format!(
            "error FETCH001: sha256 mismatch for downloads/t2.txt: expected {zeros}, got {HELLO_SHA}\n"
        )
    );
    assert_eq!((code, stdout.as_str()), (Some(1), ""));
    assert!(!work.join("downloads/t2.txt").exists());
    assert!(!work.join("downloads/t2.txt.part").exists());

    // An old file with a wrong hash is replaced or, on mismatch, deleted.
    std::fs::write(work.join("downloads/t3.txt"), "old").unwrap();
    let (code, _, _) = fetch(&work, &[&url, &zeros, "downloads/t3.txt"]);
    assert_eq!(code, Some(1));
    assert!(!work.join("downloads/t3.txt").exists());

    let upper = HELLO_SHA.to_uppercase();
    for (args, status, text) in [
        (
            vec![missing.as_str(), HELLO_SHA, "downloads/x.txt"],
            1,
            format!("FETCH002: download failed for {missing}"),
        ),
        (
            vec![url.as_str(), HELLO_SHA, "../x.txt"],
            1,
            "FETCH003: destination must be inside downloads/".to_string(),
        ),
        (
            vec![url.as_str(), HELLO_SHA, "downloads/../x.txt"],
            1,
            "FETCH003: destination must be inside downloads/".to_string(),
        ),
        (
            vec![url.as_str(), HELLO_SHA, "/tmp/downloads/x.txt"],
            1,
            "FETCH003: destination must be inside downloads/".to_string(),
        ),
        (
            vec![url.as_str(), HELLO_SHA, "downloads/"],
            1,
            "FETCH003: destination must be inside downloads/".to_string(),
        ),
        (
            vec![url.as_str(), "abc", "downloads/x.txt"],
            2,
            "FETCH000: sha256 must be 64 lowercase hex digits".to_string(),
        ),
        (
            vec![url.as_str(), upper.as_str(), "downloads/x.txt"],
            2,
            "FETCH000: sha256 must be 64 lowercase hex digits".to_string(),
        ),
        (
            vec![],
            2,
            "FETCH000: usage: fetch.sh <url> <sha256> <dest>".to_string(),
        ),
    ] {
        let (code, stdout, stderr) = fetch(&work, &args);
        assert_eq!(stderr, format!("error {text}\n"), "{args:?}");
        assert_eq!(stdout, "", "{args:?}");
        assert_eq!(code, Some(status), "{args:?}");
    }
    assert!(!dir.path().join("x.txt").exists());
    assert!(!work.join("downloads/x.txt").exists());
}

/// emu#013: a destination ending in `/` is rejected like `fetch.ps1` does,
/// with or without that folder, and nothing is written.
#[test]
fn rejects_destination_with_trailing_slash() {
    let dir = TempDir::new("fetch-slash");
    let url = source(&dir);
    let work = dir.path().join("work");
    std::fs::create_dir(&work).unwrap();
    for existing in [false, true] {
        if existing {
            std::fs::create_dir_all(work.join("downloads/a")).unwrap();
        }
        let (code, stdout, stderr) = fetch(&work, &[&url, HELLO_SHA, "downloads/a/"]);
        assert_eq!(
            (code, stdout.as_str(), stderr.as_str()),
            (
                Some(1),
                "",
                "error FETCH003: destination must be inside downloads/\n"
            ),
            "folder exists: {existing}"
        );
        assert!(!work.join("downloads/a/.part").exists());
        assert_eq!(work.join("downloads/a").exists(), existing);
    }
    // A file below a folder still works.
    let (code, stdout, _) = fetch(&work, &[&url, HELLO_SHA, "downloads/a/b.txt"]);
    assert_eq!(
        (code, stdout.as_str()),
        (Some(0), "fetch: downloads/a/b.txt downloaded\n")
    );
}
