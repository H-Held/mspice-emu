// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

mod common;

use common::{TempDir, assert_clean, assert_findings, check, hygiene};

// Built from parts, so this file does not trip its own rules.
const SLA: &str = concat!("SLA", "0044");
const LIBERTY: &str = concat!("ultimate", " liberty");
const INCLUDE_SIM: &str = concat!("#include \"", "sim_avr.h\"");
const INCLUDE_HW: &str = concat!("#include \"", "hw/core/cpu.h\"");
const SPDX: &str = concat!("SPDX-License-", "Identifier:");
const CURL: &str = concat!("cu", "rl");

fn spdx(licence: &str) -> String {
    format!("// {SPDX} {licence}\n")
}

#[test]
fn usage_errors_exit_2() {
    let dir = TempDir::new("usage");
    let none = dir.path().join("none");
    let file = dir.file("file.txt", "x");
    let none_arg = none.to_str().unwrap();
    let file_arg = file.to_str().unwrap();
    let cases: [(&[&str], String); 6] = [
        (
            &[],
            "missing command; see 'mspice-emu-hygiene --help'".to_string(),
        ),
        (
            &["check"],
            "missing directory; see 'mspice-emu-hygiene --help'".to_string(),
        ),
        (
            &["scan", "."],
            "unknown command 'scan'; see 'mspice-emu-hygiene --help'".to_string(),
        ),
        (
            &["check", ".", "x"],
            "unexpected argument 'x'; see 'mspice-emu-hygiene --help'".to_string(),
        ),
        (
            &["check", none_arg],
            format!("directory '{}' not found", none.display()),
        ),
        (
            &["check", file_arg],
            format!("directory '{}' not found", file.display()),
        ),
    ];
    for (args, text) in cases {
        let output = hygiene(args);
        assert_eq!(
            String::from_utf8(output.stderr).unwrap(),
            format!("error HYG000: {text}\n"),
            "{args:?}"
        );
        assert_eq!(output.stdout, b"", "{args:?}");
        assert_eq!(output.status.code(), Some(2), "{args:?}");
    }
}

#[test]
fn help_and_clean_directories() {
    let output = hygiene(&["--help"]);
    assert!(
        String::from_utf8(output.stdout)
            .unwrap()
            .starts_with("Usage: mspice-emu-hygiene check <dir>\n")
    );
    assert_eq!(output.status.code(), Some(0));
    // `-h` is the same as `--help` (emu#011).
    let long = hygiene(&["--help"]);
    let short = hygiene(&["-h"]);
    assert_eq!(short.status.code(), Some(0));
    assert_eq!(short.stdout, long.stdout);

    let dir = TempDir::new("empty");
    assert_clean(dir.path(), 0);
    dir.file("a.txt", "text\n");
    dir.file("src/foo.txt", "text\n");
    assert_clean(dir.path(), 2);
}

#[test]
fn skips_git_target_downloads() {
    let dir = TempDir::new("skip");
    dir.file(".git/objects/x.bin", [0u8; 4]);
    dir.file("target/release/x.exe", [0u8; 4]);
    dir.file("downloads/rom.bin", [0u8; 4]);
    dir.file("sub/.git", "gitdir: ../.git/modules/sub\n");
    assert_clean(dir.path(), 1);
    // Only at the top: a nested `target/` is checked.
    dir.file("sub/target/x.exe", [0u8; 4]);
    assert_findings(
        dir.path(),
        &[
            "error HYG001: sub/target/x.exe: binary or archive file type '.exe' is not allowed; download it with scripts/fetch.sh instead",
        ],
    );
}

#[test]
fn binary_files_hyg001() {
    let dir = TempDir::new("binary");
    dir.file("rom.bin", [0u8; 100]);
    dir.file("blob.dat", [0x61, 0x00, 0x62]);
    dir.file("x.dcp", "text");
    dir.file("UP.ZIP", "text");
    assert_findings(
        dir.path(),
        &[
            "error HYG001: UP.ZIP: binary or archive file type '.zip' is not allowed; download it with scripts/fetch.sh instead",
            "error HYG001: blob.dat: binary content (NUL byte) is not allowed; download it with scripts/fetch.sh instead",
            "error HYG001: rom.bin: binary or archive file type '.bin' is not allowed; download it with scripts/fetch.sh instead",
            "error HYG001: x.dcp: binary or archive file type '.dcp' is not allowed; download it with scripts/fetch.sh instead",
        ],
    );
}

#[test]
fn nul_after_first_8192_bytes_and_non_utf8_text_pass() {
    let dir = TempDir::new("nul-late");
    let mut bytes = vec![b'a'; 8192];
    bytes.push(0);
    dir.file("late.txt", bytes);
    dir.file("latin1.txt", [0x66, 0xFC, 0x72, 0x0A]);
    assert_clean(dir.path(), 2);
}

#[test]
fn file_size_hyg002() {
    let dir = TempDir::new("size");
    dir.file("big.txt", vec![b'a'; 1_048_576]);
    assert_clean(dir.path(), 1);
    dir.file("big.txt", vec![b'a'; 1_048_577]);
    assert_findings(
        dir.path(),
        &["error HYG002: big.txt: file is 1048577 bytes, limit is 1048576"],
    );
}

#[test]
fn licence_markers_hyg003() {
    let dir = TempDir::new("markers");
    dir.file("NOTE.md", format!("mentions {SLA}\n"));
    dir.file("LICENSE-extra", format!("{SLA}\n"));
    assert_clean(dir.path(), 2);
    dir.file(
        "x.c",
        format!("{}\n/* {SLA} */\n", spdx("GPL-2.0-or-later")),
    );
    dir.file("y.c", format!("{}{LIBERTY}\n", spdx("GPL-2.0-or-later")));
    assert_findings(
        dir.path(),
        &[
            &format!("error HYG003: x.c:3: forbidden licence marker '{SLA}'"),
            &format!(
                "error HYG003: y.c:2: forbidden licence marker '{}'",
                concat!("Ultimate", " Liberty")
            ),
        ],
    );
}

#[test]
fn vendor_directories_hyg004() {
    let dir = TempDir::new("vendor");
    dir.file("src/foo.txt", "x");
    dir.file("notes/esp-idf.txt", "file name only");
    assert_clean(dir.path(), 2);
    dir.file("esp-idf/a.txt", "x");
    dir.file("Drivers/STM32F4xx_HAL_Driver/b.txt", "x");
    dir.file("STM32CubeF4/c.txt", "x");
    dir.file("lib/cmsis/d.txt", "x");
    assert_findings(
        dir.path(),
        &[
            "error HYG004: Drivers/STM32F4xx_HAL_Driver/b.txt: vendor SDK directory 'STM32F4xx_HAL_Driver' is not allowed; build against a downloaded copy",
            "error HYG004: STM32CubeF4/c.txt: vendor SDK directory 'STM32CubeF4' is not allowed; build against a downloaded copy",
            "error HYG004: esp-idf/a.txt: vendor SDK directory 'esp-idf' is not allowed; build against a downloaded copy",
            "error HYG004: lib/cmsis/d.txt: vendor SDK directory 'cmsis' is not allowed; build against a downloaded copy",
        ],
    );
}

#[test]
fn spdx_headers_hyg005() {
    let dir = TempDir::new("spdx");
    dir.file("bridge/a.rs", spdx("GPL-2.0-or-later"));
    dir.file("simavr/b.c", format!("/* {SPDX} GPL-3.0-or-later */\n"));
    dir.file("qemu/c.c", spdx("GPL-2.0-only"));
    dir.file("qemu/c2.c", spdx("GPL-2.0-or-later"));
    dir.file(
        "scripts/x.sh",
        format!("#!/bin/sh\n# {SPDX} GPL-2.0-or-later\n"),
    );
    dir.file("qemu/fix.patch", "no header\n");
    dir.file(
        "late.rs",
        format!("{}{}", "\n".repeat(9), spdx("GPL-2.0-or-later")),
    );
    assert_clean(dir.path(), 7);

    dir.file("bridge/d.rs", "fn main() {}\n");
    dir.file("bridge/e.rs", spdx("GPL-3.0-or-later"));
    dir.file("simavr/f.c", spdx("GPL-2.0-or-later"));
    dir.file("qemu/g.c", spdx("MIT"));
    dir.file(
        "too_late.rs",
        format!("{}{}", "\n".repeat(10), spdx("GPL-2.0-or-later")),
    );
    assert_findings(
        dir.path(),
        &[
            "error HYG005: bridge/d.rs: missing SPDX-License-Identifier in first 10 lines",
            "error HYG005: bridge/e.rs: licence 'GPL-3.0-or-later' not allowed in this folder, expected 'GPL-2.0-or-later'",
            "error HYG005: qemu/g.c: licence 'MIT' not allowed in this folder, expected 'GPL-2.0-or-later' or 'GPL-2.0-only'",
            "error HYG005: simavr/f.c: licence 'GPL-2.0-or-later' not allowed in this folder, expected 'GPL-3.0-or-later'",
            "error HYG005: too_late.rs: missing SPDX-License-Identifier in first 10 lines",
        ],
    );
}

#[test]
fn simavr_separation_hyg006() {
    let dir = TempDir::new("simavr");
    dir.file(
        "simavr/s.c",
        format!("{}{INCLUDE_SIM}\n", spdx("GPL-3.0-or-later")),
    );
    dir.file("simavr/Cargo.toml", "[dependencies]\nsimavr = \"1\"\n");
    dir.file("docs/x.md", format!("{INCLUDE_SIM}\n"));
    assert_clean(dir.path(), 3);

    dir.file(
        "qemu/h.c",
        format!("{INCLUDE_SIM}\n{}", spdx("GPL-2.0-or-later")),
    );
    dir.file(
        "bridge/Cargo.toml",
        "[package]\nname = \"b\"\n\n[dependencies]\nsimavr = \"1\"\n",
    );
    dir.file(
        "cli/Cargo.toml",
        "[dependencies.simavr-sys]\nversion = \"1\"\n",
    );
    dir.file(
        "simavr/q.c",
        format!("{INCLUDE_HW}\n{}", spdx("GPL-3.0-or-later")),
    );
    assert_findings(
        dir.path(),
        &[
            "error HYG006: bridge/Cargo.toml:5: simavr (GPL-3.0) code must stay in simavr/",
            "error HYG006: cli/Cargo.toml:1: simavr (GPL-3.0) code must stay in simavr/",
            "error HYG006: qemu/h.c:1: simavr (GPL-3.0) code must stay in simavr/",
            "error HYG006: simavr/q.c:1: simavr/ must not use QEMU code",
        ],
    );
}

#[test]
fn direct_downloads_hyg008() {
    let dir = TempDir::new("downloads");
    let header = format!("#!/bin/sh\n# {SPDX} GPL-2.0-or-later\n");
    dir.file(
        "scripts/get.sh",
        format!("{header}sh scripts/fetch.sh $URL $H downloads/a\n"),
    );
    dir.file("scripts/fetch.sh", format!("{header}{CURL} -o x y\n"));
    dir.file("docs/how.txt", format!("{CURL} is used by fetch.sh\n"));
    assert_clean(dir.path(), 3);

    dir.file(
        "scripts/bad.sh",
        format!("{header}{CURL} -O https://example.invalid/x\n"),
    );
    dir.file(
        "scripts/bad.ps1",
        format!(
            "# {SPDX} GPL-2.0-or-later\n{} -Uri x\n",
            concat!("Invoke-", "WebRequest")
        ),
    );
    assert_findings(
        dir.path(),
        &[
            "error HYG008: scripts/bad.ps1:2: direct download; use scripts/fetch.sh with a pinned SHA-256",
            "error HYG008: scripts/bad.sh:3: direct download; use scripts/fetch.sh with a pinned SHA-256",
        ],
    );
}

const TABLE_HEAD: &str = "## External programs (not part of this repository)\n\n| Program | Version | Licence | Used as | Obtained by |\n|---|---|---|---|---|\n";

#[test]
fn third_party_table_hyg007_hyg009() {
    let dir = TempDir::new("third-party");
    dir.file(
        "THIRD_PARTY.md",
        format!("# Third-party\n\n{TABLE_HEAD}| QEMU | 9 | GPL-2.0 `verify` | child | fetch |\n\nText after.\n"),
    );
    assert_clean(dir.path(), 1);

    dir.file(
        "THIRD_PARTY.md",
        format!("# Third-party\n\n{TABLE_HEAD}| QEMU | 9 |  | child | fetch |\n| simavr | 1 | GPL-3.0 | linked |  |\n"),
    );
    assert_findings(
        dir.path(),
        &[
            "error HYG009: THIRD_PARTY.md:7: external program row has empty column 'Licence'",
            "error HYG009: THIRD_PARTY.md:8: external program row has empty column 'Obtained by'",
        ],
    );

    dir.file(
        "THIRD_PARTY.md",
        "# Third-party components\n\n| Component | Version |\n|---|---|\n",
    );
    assert_findings(
        dir.path(),
        &["error HYG007: THIRD_PARTY.md: table 'External programs' not found"],
    );
}

#[test]
fn allow_file_hyg001_hyg002_only() {
    let dir = TempDir::new("allow");
    dir.file("rom.bin", [0u8; 10]);
    dir.file("big.txt", vec![b'a'; 1_048_577]);
    dir.file(
        ".hygiene-allow",
        "# Every entry needs Henry's decision.\nrom.bin test fixture\nbig.txt test fixture\n",
    );
    assert_clean(dir.path(), 3);

    dir.file("y.c", format!("{}{SLA}\n", spdx("GPL-2.0-or-later")));
    dir.file(
        ".hygiene-allow",
        "rom.bin test fixture\nbig.txt test fixture\ny.c fixture\n",
    );
    assert_findings(
        dir.path(),
        &[&format!(
            "error HYG003: y.c:2: forbidden licence marker '{SLA}'"
        )],
    );
}

#[test]
fn allow_file_bad_line_exit_2() {
    let dir = TempDir::new("allow-bad");
    dir.file("rom.bin", [0u8; 10]);
    for text in ["rom.bin\n", "rom.bin   \n", "# c\nok reason\nrom.bin\n"] {
        dir.file(".hygiene-allow", text);
        let line = text.lines().count();
        let (code, stdout, stderr) = check(dir.path());
        assert_eq!(
            stderr,
            format!("error HYG000: .hygiene-allow:{line}: entry needs a path and a reason\n"),
            "{text:?}"
        );
        assert_eq!(stdout, "");
        assert_eq!(code, Some(2));
    }
}

#[test]
fn several_findings_in_one_file_in_line_order() {
    let dir = TempDir::new("several");
    dir.file(
        "esp-idf/x.c",
        format!("{INCLUDE_SIM}\n{SLA}\n{INCLUDE_SIM}\n"),
    );
    assert_findings(
        dir.path(),
        &[
            "error HYG004: esp-idf/x.c: vendor SDK directory 'esp-idf' is not allowed; build against a downloaded copy",
            "error HYG005: esp-idf/x.c: missing SPDX-License-Identifier in first 10 lines",
            "error HYG006: esp-idf/x.c:1: simavr (GPL-3.0) code must stay in simavr/",
            &format!("error HYG003: esp-idf/x.c:2: forbidden licence marker '{SLA}'"),
            "error HYG006: esp-idf/x.c:3: simavr (GPL-3.0) code must stay in simavr/",
        ],
    );
}

#[cfg(unix)]
#[test]
fn symlinks_are_not_followed() {
    let dir = TempDir::new("symlink");
    let outside = TempDir::new("symlink-target");
    outside.file("rom.bin", [0u8; 10]);
    std::os::unix::fs::symlink(outside.path(), dir.path().join("linked")).unwrap();
    std::os::unix::fs::symlink(outside.path().join("rom.bin"), dir.path().join("fw.txt")).unwrap();
    assert_clean(dir.path(), 2);
    std::os::unix::fs::symlink(outside.path().join("rom.bin"), dir.path().join("rom.bin")).unwrap();
    assert_findings(
        dir.path(),
        &[
            "error HYG001: rom.bin: binary or archive file type '.bin' is not allowed; download it with scripts/fetch.sh instead",
        ],
    );
}
