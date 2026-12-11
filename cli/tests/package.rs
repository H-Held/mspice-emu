// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! emu#018 R1, R3, R5, R6, R10: `scripts/package.sh` in a temporary Git
//! copy of the repository with placeholder files in `downloads/`.

#![cfg(target_os = "linux")]
// clippy.toml covers only test functions, not their helpers.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use mspice_emu_bridge::rom::sha256_hex;

const NAME: &str = "mspice-emu-7.8.9-x86_64-unknown-linux-gnu";
const SOURCE: &str = "mspice-emu-7.8.9-source";

/// Placeholder downloads: path below `downloads/`, executable.
const DOWNLOADS: [(&str, bool); 27] = [
    ("simavr/mspice-emu-simavr", true),
    ("avr/simavr-1.7.tar.gz", false),
    ("avr/simavr-1.7/COPYING", false),
    ("avr/avr-gcc-15.2.0-x64-linux/bin/avr-gcc", true),
    ("esp32/qemu/bin/qemu-system-xtensa", true),
    ("esp32/qemu/share/qemu/esp32s3_rev0_rom.bin", false),
    ("esp32/qemu/share/qemu/esp32_rev3_rom.bin", false),
    ("esp32/qemu/share/qemu/keymaps/en-us", false),
    ("esp32/qemu-src.tar.xz", false),
    ("esp32/qemu-src/COPYING", false),
    ("esp32/qemu-src/COPYING.LIB", false),
    ("esp32/esp-idf-v6.1.1/README.md", false),
    ("renode/renode", true),
    ("renode/Renode.deps.json", false),
    ("renode/licenses/d-license", false),
    ("renode/.mspice-sha256", false),
    ("verilator/install/bin/verilator", true),
    ("verilator/install/bin/verilator_bin_dbg", true),
    (
        "verilator/install/share/verilator/include/verilated.cpp",
        false,
    ),
    ("verilator/install/.mspice-sha256", false),
    ("verilator/verilator-5.054.tar.gz", false),
    ("verilator/verilator-5.054/LICENSE", false),
    ("examples/avr/blink.elf", false),
    ("examples/esp32s3/blink.bin", false),
    ("examples/esp32s3/build-blink/bootloader.bin", false),
    ("examples/stm32/f4/blink.elf", false),
    ("examples/stm32/g0/blink.elf", false),
];

/// Files of the package besides `manifest.json`, `licenses/` and the copies
/// of the repository files.
const SHIPPED: [&str; 14] = [
    "mspice-emu",
    "emulators/simavr/mspice-emu-simavr",
    "emulators/esp32/qemu/bin/qemu-system-xtensa",
    "emulators/esp32/qemu/share/qemu/keymaps/en-us",
    "emulators/renode/renode",
    "emulators/renode/Renode.deps.json",
    "emulators/renode/licenses/d-license",
    "emulators/verilator/install/bin/verilator",
    "emulators/verilator/install/share/verilator/include/verilated.cpp",
    "emulators/verilator/install/.mspice-sha256",
    "examples/avr/blink.elf",
    "examples/esp32s3/blink.bin",
    "examples/stm32/f4/blink.elf",
    "examples/stm32/g0/blink.elf",
];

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
struct Repo(PathBuf);

impl Repo {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("mspice-emu-pkg-{}-{tag}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("scripts")).unwrap();
        for script in ["package.sh", "package_zip.py"] {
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
        fs::create_dir_all(dir.join("qemu/patches")).unwrap();
        fs::write(dir.join("qemu/patches/0001.patch"), "patch\n").unwrap();
        fs::write(dir.join(".gitignore"), "/downloads/\n/dist/\n/bin/\n").unwrap();
        for (file, executable) in DOWNLOADS {
            let path = dir.join("downloads").join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, format!("{file}\n")).unwrap();
            if executable {
                chmod(&path, 0o755);
            }
        }
        // R5: a built RTL model in the cache never goes into an archive.
        let rtl = dir.join("downloads/rtl-cache/abc/obj/mspice-rtl");
        fs::create_dir_all(rtl.parent().unwrap()).unwrap();
        fs::write(&rtl, "rtl\n").unwrap();
        fs::create_dir_all(dir.join("bin")).unwrap();
        fs::write(dir.join("bin/mspice-emu"), "mspice-emu binary\n").unwrap();
        chmod(&dir.join("bin/mspice-emu"), 0o755);
        git(&dir, &["init", "-q", "-b", "main"]);
        git(&dir, &["add", "-A"]);
        git(&dir, &["commit", "-q", "-m", "init"]);
        Self(dir)
    }

    fn package(&self) -> Output {
        Command::new("bash")
            .arg(self.0.join("scripts/package.sh"))
            .current_dir(&self.0)
            .env("MSPICE_EMU_PACKAGE_BINARY", self.0.join("bin/mspice-emu"))
            .output()
            .unwrap()
    }

    fn dist(&self, file: &str) -> PathBuf {
        self.0.join("dist").join(file)
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn chmod(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

fn ok(out: &Output) {
    assert!(
        out.status.success(),
        "package failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// Unpacks `zip` into a fresh folder; returns it.
fn unpack(zip: &Path, tag: &str) -> PathBuf {
    let dir = zip.with_file_name(format!("unpacked-{tag}"));
    let _ = fs::remove_dir_all(&dir);
    let out = Command::new("unzip")
        .arg("-q")
        .arg(zip)
        .arg("-d")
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

/// Relative paths of every file below `dir`, sorted.
fn listing(dir: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(next) = stack.pop() {
        for entry in fs::read_dir(next).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                found.push(
                    path.strip_prefix(dir)
                        .unwrap()
                        .to_string_lossy()
                        .into_owned(),
                );
            }
        }
    }
    found.sort();
    found
}

/// `"path" -> ("sha256", size)` of `manifest.json`, plus name, version and
/// platform. Small parser: the file is written by `package_zip.py`.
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
fn package_contents_licences_and_manifest() {
    let r = Repo::new("contents");
    let out = r.package();
    ok(&out);
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        format!("dist/{NAME}.zip\ndist/{SOURCE}.zip\n")
    );
    let dir = unpack(&r.dist(&format!("{NAME}.zip")), "pkg");
    assert_eq!(
        listing(&dir)
            .iter()
            .filter(|p| !p.starts_with(NAME))
            .count(),
        0
    );
    let top = dir.join(NAME);
    let files = listing(&top);
    let mut expected: Vec<String> = SHIPPED.iter().map(ToString::to_string).collect();
    expected.push("manifest.json".to_string());
    expected.extend(["LICENSE", "THIRD_PARTY.md", "README.md", "CHANGELOG.md"].map(String::from));
    expected.extend(
        [
            "README.md",
            "SOURCE.md",
            "mspice-emu-GPL-2.0-or-later.txt",
            "QEMU-COPYING.txt",
            "QEMU-COPYING.LIB.txt",
            "simavr-COPYING.txt",
            "Verilator-LICENSE.txt",
        ]
        .map(|f| format!("licenses/{f}")),
    );
    expected.sort();
    assert_eq!(files, expected);
    // R10: no ROM; R1: no debug programs, compilers, ESP-IDF; R5: no RTL model.
    for file in &files {
        assert!(
            !file.contains("rom.bin") && !file.ends_with("_dbg"),
            "{file}"
        );
        assert!(
            !file.contains("mspice-rtl") && !file.contains("avr-gcc"),
            "{file}"
        );
        assert!(
            !file.contains("esp-idf") && !file.contains("build-blink"),
            "{file}"
        );
    }
    // Shipped bytes are the downloads; executables keep their mode.
    assert_eq!(
        fs::read_to_string(top.join("emulators/esp32/qemu/bin/qemu-system-xtensa")).unwrap(),
        "esp32/qemu/bin/qemu-system-xtensa\n"
    );
    use std::os::unix::fs::PermissionsExt;
    for (file, mode) in [
        ("mspice-emu", 0o755),
        ("emulators/renode/renode", 0o755),
        ("emulators/verilator/install/bin/verilator", 0o755),
        ("manifest.json", 0o644),
        ("examples/avr/blink.elf", 0o644),
    ] {
        let found = fs::metadata(top.join(file)).unwrap().permissions().mode() & 0o777;
        assert_eq!(found, mode, "{file}");
    }
    assert_eq!(
        fs::read_to_string(top.join("licenses/QEMU-COPYING.txt")).unwrap(),
        "esp32/qemu-src/COPYING\n"
    );
    let source_md = fs::read_to_string(top.join("licenses/SOURCE.md")).unwrap();
    assert!(
        source_md.contains(&format!("`{SOURCE}.zip`")),
        "{source_md}"
    );
    // R6: version, platform and SHA-256 and size of every other file.
    let (head, entries) = manifest(&fs::read_to_string(top.join("manifest.json")).unwrap());
    assert_eq!(head, ["mspice-emu", "7.8.9", "x86_64-unknown-linux-gnu"]);
    let others: Vec<&String> = files.iter().filter(|f| *f != "manifest.json").collect();
    assert_eq!(entries.keys().collect::<Vec<_>>(), others);
    for (file, (sha, size)) in &entries {
        let bytes = fs::read(top.join(file)).unwrap();
        assert_eq!(*sha, sha256_hex(&bytes), "{file}");
        assert_eq!(*size, bytes.len() as u64, "{file}");
    }
}

#[test]
fn source_archive_has_repository_and_upstream_sources() {
    let r = Repo::new("source");
    ok(&r.package());
    let dir = unpack(&r.dist(&format!("{SOURCE}.zip")), "src");
    let files = listing(&dir.join(SOURCE));
    for file in [
        "README.md",
        "mspice-emu/scripts/package.sh",
        "mspice-emu/qemu/patches/0001.patch",
        "mspice-emu/LICENSE",
        "upstream/qemu-esp_develop_9.2.2_20261109-src.tar.xz",
        "upstream/simavr-1.7.tar.gz",
        "upstream/verilator-5.054.tar.gz",
    ] {
        assert!(files.iter().any(|f| f == file), "{file} missing: {files:?}");
    }
    // Only tracked files of the repository; no downloads, no RTL model (R5).
    for file in &files {
        assert!(
            !file.contains("downloads/") && !file.contains("mspice-rtl"),
            "{file}"
        );
    }
    assert_eq!(
        fs::read_to_string(dir.join(SOURCE).join("upstream/simavr-1.7.tar.gz")).unwrap(),
        "avr/simavr-1.7.tar.gz\n"
    );
}

#[test]
fn same_commit_gives_same_bytes_and_sums_check() {
    let r = Repo::new("same");
    ok(&r.package());
    let first = fs::read(r.dist(&format!("{NAME}.zip"))).unwrap();
    let first_source = fs::read(r.dist(&format!("{SOURCE}.zip"))).unwrap();
    ok(&r.package());
    assert_eq!(fs::read(r.dist(&format!("{NAME}.zip"))).unwrap(), first);
    assert_eq!(
        fs::read(r.dist(&format!("{SOURCE}.zip"))).unwrap(),
        first_source
    );
    let sums = fs::read_to_string(r.dist("SHA256SUMS")).unwrap();
    assert_eq!(
        sums,
        format!(
            "{}  {SOURCE}.zip\n{}  {NAME}.zip\n",
            sha256_hex(&first_source),
            sha256_hex(&first)
        )
    );
    let check = Command::new("sha256sum")
        .args(["-c", "SHA256SUMS"])
        .current_dir(r.0.join("dist"))
        .output()
        .unwrap();
    assert!(check.status.success());
}

#[test]
fn missing_download_names_file_and_script() {
    let r = Repo::new("missing");
    fs::remove_file(r.0.join("downloads/verilator/install/bin/verilator")).unwrap();
    let out = r.package();
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        "package: missing downloads/verilator/install/bin/verilator; run scripts/fetch-verilator.sh\n"
    );
    assert!(!r.0.join("dist").exists());
}

#[test]
fn dirty_tree_and_wrong_tag_stop() {
    let r = Repo::new("dirty");
    fs::write(r.0.join("README.md"), "changed\n").unwrap();
    let out = r.package();
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        "package: working tree not clean\n"
    );
    git(&r.0, &["checkout", "-q", "README.md"]);
    git(&r.0, &["tag", "v1.0.0"]);
    let out = r.package();
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        "package: tag v1.0.0 does not match Cargo.toml 7.8.9\n"
    );
    assert!(!r.0.join("dist").exists());
}

#[test]
fn changed_byte_no_longer_matches_the_manifest() {
    // R6: the installer finds a damaged file through manifest.json.
    let r = Repo::new("damaged");
    ok(&r.package());
    let top = unpack(&r.dist(&format!("{NAME}.zip")), "dmg").join(NAME);
    let (_, entries) = manifest(&fs::read_to_string(top.join("manifest.json")).unwrap());
    let file = top.join("emulators/simavr/mspice-emu-simavr");
    let mut bytes = fs::read(&file).unwrap();
    bytes[0] ^= 1;
    assert_ne!(
        sha256_hex(&bytes),
        entries["emulators/simavr/mspice-emu-simavr"].0
    );
}
