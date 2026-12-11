// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! emu#018 R1, R5, R6, R10: `scripts/package.ps1` (Windows package) in a
//! temporary Git copy of the repository with placeholder files in
//! `downloads/`. Runs where a PowerShell is found: Windows PowerShell or
//! `pwsh` on Windows (always), `pwsh` on Linux and macOS (the CI runners have
//! it; there with `MSPICE_EMU_PACKAGE_ANY_OS=1`, which only lifts the OS
//! check). Without `pwsh` on Linux or macOS the tests say so and pass.

// clippy.toml covers only test functions, not their helpers.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use mspice_emu_bridge::rom::sha256_hex;

const NAME: &str = "mspice-emu-7.8.9-x86_64-pc-windows-msvc";

/// Placeholder downloads below `downloads/`.
const DOWNLOADS: [&str; 22] = [
    "esp32/qemu-win/bin/qemu-system-xtensa.exe",
    "esp32/qemu-win/bin/libglib-2.0-0.dll",
    "esp32/qemu-win/bin/libslirp-0.dll",
    "esp32/qemu-win/share/qemu/esp32s3_rev0_rom.bin",
    "esp32/qemu-win/share/qemu/esp32_rev3_rom.bin",
    "esp32/qemu-win/share/qemu/keymaps/en-us",
    "esp32/qemu-win/licenses/libraries.md",
    "esp32/qemu-win/licenses/QEMU-COPYING.txt",
    "esp32/qemu-win/licenses/QEMU-COPYING.LIB.txt",
    "esp32/qemu-win/licenses/mingw64-glib2/COPYING",
    "esp32/qemu-win/licenses/libslirp/COPYRIGHT",
    "esp32/qemu-win-sources/libslirp-4.8.0.tar.gz",
    "renode/renode.exe",
    "renode/Renode.deps.json",
    "renode/licenses/d-license",
    "renode/.mspice-sha256",
    "examples/avr/blink.elf",
    "examples/esp32s3/blink.bin",
    "examples/esp32s3/build-blink/bootloader.bin",
    "examples/stm32/f4/blink.elf",
    "examples/stm32/g0/blink.elf",
    "simavr/mspice-emu-simavr",
];

/// Every file of the package besides `manifest.json`.
const SHIPPED: [&str; 23] = [
    "CHANGELOG.md",
    "LICENSE",
    "README.md",
    "THIRD_PARTY.md",
    "emulators/esp32/qemu/bin/libglib-2.0-0.dll",
    "emulators/esp32/qemu/bin/libslirp-0.dll",
    "emulators/esp32/qemu/bin/qemu-system-xtensa.exe",
    "emulators/esp32/qemu/share/qemu/keymaps/en-us",
    "emulators/renode/Renode.deps.json",
    "emulators/renode/licenses/d-license",
    "emulators/renode/renode.exe",
    "examples/esp32s3/blink.bin",
    "examples/stm32/f4/blink.elf",
    "examples/stm32/g0/blink.elf",
    "licenses/QEMU-COPYING.LIB.txt",
    "licenses/QEMU-COPYING.txt",
    "licenses/README.md",
    "licenses/SOURCE.md",
    "licenses/mspice-emu-GPL-2.0-or-later.txt",
    "licenses/qemu-dlls/libraries.md",
    "licenses/qemu-dlls/libslirp/COPYRIGHT",
    "licenses/qemu-dlls/mingw64-glib2/COPYING",
    "mspice-emu.exe",
];

/// The PowerShell to run the script with, or `None` (Linux and macOS
/// without `pwsh`).
fn powershell() -> Option<&'static str> {
    let found = |program: &str| {
        Command::new(program)
            .args(["-NoProfile", "-Command", "exit 0"])
            .output()
            .is_ok_and(|out| out.status.success())
    };
    if found("pwsh") {
        Some("pwsh")
    } else if cfg!(windows) {
        assert!(found("powershell"), "no PowerShell on Windows");
        Some("powershell")
    } else {
        eprintln!("pwsh not found: package.ps1 tests not run here (CI runners have it)");
        None
    }
}

fn python() -> &'static str {
    if cfg!(windows) { "python" } else { "python3" }
}

fn script_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../scripts")
}

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .current_dir(dir)
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.autocrlf=false",
        ])
        .args(args)
        .env("GIT_COMMITTER_DATE", "2026-01-02T03:04:05Z")
        .env("GIT_AUTHOR_DATE", "2026-01-02T03:04:05Z")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// Temporary repository with the package scripts and placeholder downloads.
struct Repo {
    dir: PathBuf,
    shell: &'static str,
}

impl Repo {
    fn new(tag: &str) -> Option<Self> {
        let shell = powershell()?;
        let dir =
            std::env::temp_dir().join(format!("mspice-emu-pkgw-{}-{tag}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("scripts")).unwrap();
        for script in ["package.ps1", "package_zip.py"] {
            fs::copy(script_dir().join(script), dir.join("scripts").join(script)).unwrap();
        }
        fs::write(
            dir.join("Cargo.toml"),
            "[workspace]\nmembers = []\n\n[workspace.package]\nversion = \"7.8.9\"\n",
        )
        .unwrap();
        for file in ["LICENSE", "THIRD_PARTY.md", "README.md", "CHANGELOG.md"] {
            fs::write(dir.join(file), format!("{file}\n")).unwrap();
        }
        fs::write(dir.join(".gitignore"), "/downloads/\n/dist/\n/bin/\n").unwrap();
        for file in DOWNLOADS {
            let path = dir.join("downloads").join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, format!("{file}\n")).unwrap();
        }
        // R5: a built RTL model in the cache never goes into the package.
        let rtl = dir.join("downloads/rtl-cache/abc/obj/mspice-rtl.exe");
        fs::create_dir_all(rtl.parent().unwrap()).unwrap();
        fs::write(&rtl, "rtl\n").unwrap();
        fs::create_dir_all(dir.join("bin")).unwrap();
        fs::write(dir.join("bin/mspice-emu.exe"), "mspice-emu binary\n").unwrap();
        git(&dir, &["init", "-q", "-b", "main"]);
        git(&dir, &["add", "-A"]);
        git(&dir, &["commit", "-q", "-m", "init"]);
        Some(Self { dir, shell })
    }

    fn package(&self) -> Output {
        Command::new(self.shell)
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
            .arg(self.dir.join("scripts/package.ps1"))
            .current_dir(&self.dir)
            .env(
                "MSPICE_EMU_PACKAGE_BINARY",
                self.dir.join("bin/mspice-emu.exe"),
            )
            .env("MSPICE_EMU_PACKAGE_ANY_OS", "1")
            .output()
            .unwrap()
    }

    fn dist(&self, file: &str) -> PathBuf {
        self.dir.join("dist").join(file)
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn ok(out: &Output) {
    assert!(
        out.status.success(),
        "package failed: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

/// Unpacks `zip` (Python: no `unzip` on Windows) into a fresh folder.
fn unpack(zip: &Path, tag: &str) -> PathBuf {
    let dir = zip.with_file_name(format!("unpacked-{tag}"));
    let _ = fs::remove_dir_all(&dir);
    let out = Command::new(python())
        .args([
            "-I",
            "-c",
            "import sys, zipfile; zipfile.ZipFile(sys.argv[1]).extractall(sys.argv[2])",
        ])
        .arg(zip)
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    dir
}

/// Relative paths (with `/`) of every file below `dir`, sorted.
fn listing(dir: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(next) = stack.pop() {
        for entry in fs::read_dir(next).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let rel = path.strip_prefix(dir).unwrap().to_string_lossy();
                found.push(rel.replace('\\', "/"));
            }
        }
    }
    found.sort();
    found
}

/// `"path" -> ("sha256", size)` of `manifest.json`, plus name, version and
/// platform (file written by `package_zip.py`).
fn manifest(text: &str) -> (Vec<String>, BTreeMap<String, (String, u64)>) {
    let field = |line: &str| {
        line.split_once(": ")
            .map(|(_, value)| value.trim_end_matches(',').trim_matches('"').to_string())
            .unwrap()
    };
    let mut head = Vec::new();
    let mut files = BTreeMap::new();
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    for (i, line) in lines.iter().enumerate() {
        if line.starts_with("\"name\"")
            || line.starts_with("\"version\"")
            || line.starts_with("\"platform\"")
        {
            head.push(field(line));
        }
        if line.starts_with("\"path\"") {
            files.insert(
                field(line),
                (field(lines[i + 1]), field(lines[i + 2]).parse().unwrap()),
            );
        }
    }
    (head, files)
}

#[test]
fn windows_package_contents_licences_and_manifest() {
    let Some(r) = Repo::new("contents") else {
        return;
    };
    let out = r.package();
    ok(&out);
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        format!("dist/{NAME}.zip")
    );
    let top = unpack(&r.dist(&format!("{NAME}.zip")), "contents").join(NAME);
    let mut want: Vec<String> = SHIPPED.iter().map(|s| (*s).to_string()).collect();
    want.push("manifest.json".to_string());
    want.sort();
    // R1: no simavr, Verilator, RTL driver or AVR example on Windows; R10: no
    // ROM; R5: no RTL model; no build folders of the examples.
    assert_eq!(listing(&top), want);
    let (head, files) = manifest(&fs::read_to_string(top.join("manifest.json")).unwrap());
    assert_eq!(head, ["mspice-emu", "7.8.9", "x86_64-pc-windows-msvc"]);
    assert_eq!(files.len(), SHIPPED.len());
    for rel in SHIPPED {
        let bytes = fs::read(top.join(rel)).unwrap();
        assert_eq!(
            files.get(rel),
            Some(&(sha256_hex(&bytes), bytes.len() as u64)),
            "{rel}"
        );
    }
    let readme = fs::read_to_string(top.join("licenses/README.md")).unwrap();
    for part in [
        "`mspice-emu.exe`",
        "`emulators/esp32/qemu/bin/*.dll`",
        "`qemu-dlls/libraries.md`",
    ] {
        assert!(
            readme.contains(part),
            "{part} missing in licenses/README.md"
        );
    }
    assert!(!readme.contains('\r'), "CRLF in licenses/README.md");
    let source = fs::read_to_string(top.join("licenses/SOURCE.md")).unwrap();
    assert!(source.contains("`mspice-emu-7.8.9-source.zip`"), "{source}");
    let sums = fs::read_to_string(r.dist("SHA256SUMS")).unwrap();
    let zip = fs::read(r.dist(&format!("{NAME}.zip"))).unwrap();
    assert_eq!(sums, format!("{}  {NAME}.zip\n", sha256_hex(&zip)));
}

#[test]
fn windows_package_same_bytes_and_other_sums_kept() {
    let Some(r) = Repo::new("bytes") else { return };
    // A line of the Linux package (scripts/package.sh) stays, sorted by name.
    fs::create_dir_all(r.dir.join("dist")).unwrap();
    let linux = "0000000000000000000000000000000000000000000000000000000000000000  mspice-emu-7.8.9-x86_64-unknown-linux-gnu.zip";
    fs::write(r.dist("SHA256SUMS"), format!("{linux}\n")).unwrap();
    ok(&r.package());
    let first = fs::read(r.dist(&format!("{NAME}.zip"))).unwrap();
    ok(&r.package());
    let second = fs::read(r.dist(&format!("{NAME}.zip"))).unwrap();
    assert_eq!(sha256_hex(&first), sha256_hex(&second));
    let sums = fs::read_to_string(r.dist("SHA256SUMS")).unwrap();
    assert_eq!(
        sums,
        format!("{}  {NAME}.zip\n{linux}\n", sha256_hex(&first))
    );
}

#[test]
fn windows_package_missing_download_names_file_and_script() {
    let Some(r) = Repo::new("missing") else {
        return;
    };
    fs::remove_file(r.dir.join("downloads/esp32/qemu-win/licenses/libraries.md")).unwrap();
    let out = r.package();
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&out.stderr).trim(),
        "package: missing downloads/esp32/qemu-win/licenses/libraries.md; run scripts/build-qemu-windows.sh"
    );
    assert!(!r.dist(&format!("{NAME}.zip")).exists());
}

#[test]
fn windows_package_dirty_tree_and_wrong_tag_stop() {
    let Some(r) = Repo::new("stop") else { return };
    git(&r.dir, &["tag", "v1.0.0"]);
    let out = r.package();
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&out.stderr).trim(),
        "package: tag v1.0.0 does not match Cargo.toml 7.8.9"
    );
    git(&r.dir, &["tag", "-d", "v1.0.0"]);
    fs::write(r.dir.join("README.md"), "changed\n").unwrap();
    let out = r.package();
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&out.stderr).trim(),
        "package: working tree not clean"
    );
}

/// Without `MSPICE_EMU_PACKAGE_ANY_OS` the script refuses other systems.
#[cfg(not(windows))]
#[test]
fn windows_package_refuses_other_systems() {
    let Some(r) = Repo::new("os") else { return };
    let out = Command::new(r.shell)
        .args(["-NoProfile", "-File"])
        .arg(r.dir.join("scripts/package.ps1"))
        .current_dir(&r.dir)
        .env(
            "MSPICE_EMU_PACKAGE_BINARY",
            r.dir.join("bin/mspice-emu.exe"),
        )
        .env_remove("MSPICE_EMU_PACKAGE_ANY_OS")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&out.stderr).trim(),
        "package: only Windows x86_64 is supported"
    );
}
