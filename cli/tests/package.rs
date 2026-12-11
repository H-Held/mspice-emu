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

/// Plain file, executable script, executable ELF program (starts with the
/// ELF magic; `package.sh` bundles libraries only for those).
const FILE: u8 = 0;
const SCRIPT: u8 = 1;
const ELF: u8 = 2;

/// Placeholder downloads: path below `downloads/` and kind.
const DOWNLOADS: [(&str, u8); 28] = [
    ("simavr/mspice-emu-simavr", ELF),
    ("avr/simavr-1.7.tar.gz", FILE),
    ("avr/simavr-1.7/COPYING", FILE),
    ("avr/avr-gcc-15.2.0-x64-linux/bin/avr-gcc", ELF),
    ("esp32/qemu/bin/qemu-system-xtensa", ELF),
    ("esp32/qemu/share/qemu/esp32s3_rev0_rom.bin", FILE),
    ("esp32/qemu/share/qemu/esp32_rev3_rom.bin", FILE),
    ("esp32/qemu/share/qemu/keymaps/en-us", FILE),
    ("esp32/qemu-src.tar.xz", FILE),
    ("esp32/qemu-src/COPYING", FILE),
    ("esp32/qemu-src/COPYING.LIB", FILE),
    ("esp32/esp-idf-v6.1.1/README.md", FILE),
    ("renode/renode", ELF),
    ("renode/Renode.deps.json", FILE),
    ("renode/licenses/d-license", FILE),
    ("renode/.mspice-sha256", FILE),
    ("verilator/install/bin/verilator", SCRIPT),
    ("verilator/install/bin/verilator_bin", ELF),
    ("verilator/install/bin/verilator_bin_dbg", ELF),
    (
        "verilator/install/share/verilator/include/verilated.cpp",
        FILE,
    ),
    ("verilator/install/.mspice-sha256", FILE),
    ("verilator/verilator-5.054.tar.gz", FILE),
    ("verilator/verilator-5.054/LICENSE", FILE),
    ("examples/avr/blink.elf", FILE),
    ("examples/esp32s3/blink.bin", FILE),
    ("examples/esp32s3/build-blink/bootloader.bin", FILE),
    ("examples/stm32/f4/blink.elf", FILE),
    ("examples/stm32/g0/blink.elf", FILE),
];

/// Files of the package besides `manifest.json`, `licenses/` and the copies
/// of the repository files.
const SHIPPED: [&str; 20] = [
    "mspice-emu",
    "emulators/simavr/mspice-emu-simavr",
    "emulators/esp32/qemu/bin/qemu-system-xtensa",
    "emulators/esp32/qemu/share/qemu/keymaps/en-us",
    "emulators/renode/renode",
    "emulators/renode/Renode.deps.json",
    "emulators/renode/licenses/d-license",
    "emulators/verilator/install/bin/verilator",
    "emulators/verilator/install/bin/verilator_bin",
    "emulators/fpga/driver.cpp",
    "emulators/lib/libelf.so.1",
    "emulators/lib/libgcrypt.so.20",
    "emulators/lib/libglib-2.0.so.0",
    "emulators/lib/libz.so.1",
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

/// Stand-ins for the tools of the Ubuntu build host (R8), in `<dir>/bin`:
/// `ldd` (fixed libraries per program name), `patchelf` (logs its
/// arguments to `<dir>/patchelf.log`), `dpkg-query` (owner, version and
/// source package of the test libraries), `apt-get source` (one `.dsc` per
/// source package). Libraries in `<dir>/sys`, copyright files in
/// `<dir>/doc/<package>/copyright`.
fn stubs(dir: &Path) {
    let bin = dir.join("bin");
    fs::create_dir_all(&bin).unwrap();
    fs::create_dir_all(dir.join("sys")).unwrap();
    for (lib, package) in [
        ("libglib-2.0.so.0", "libglib2.0-0"),
        ("libgcrypt.so.20", "libgcrypt20"),
        ("libz.so.1", "zlib1g"),
        ("libelf.so.1", "libelf1"),
        ("libunowned.so.1", ""),
    ] {
        // Real file behind a link, as on the system.
        fs::write(dir.join("sys").join(format!("{lib}.9")), format!("{lib}\n")).unwrap();
        std::os::unix::fs::symlink(format!("{lib}.9"), dir.join("sys").join(lib)).unwrap();
        if !package.is_empty() {
            let doc = dir.join("doc").join(package);
            fs::create_dir_all(&doc).unwrap();
            fs::write(doc.join("copyright"), format!("copyright of {package}\n")).unwrap();
        }
    }
    let sys = dir.join("sys");
    let sys = sys.display();
    let script = |name: &str, text: String| {
        fs::write(bin.join(name), format!("#!/bin/sh\n{text}")).unwrap();
        chmod(&bin.join(name), 0o755);
    };
    script(
        "ldd",
        format!(
            r#"base="	linux-vdso.so.1 (0x1)
	libc.so.6 => /lib/x86_64-linux-gnu/libc.so.6 (0x2)
	/lib64/ld-linux-x86-64.so.2 (0x3)"
case "$(basename "$1")" in
  qemu-system-xtensa) printf '%s\n' "	libglib-2.0.so.0 => {sys}/libglib-2.0.so.0 (0x4)" "	libgcrypt.so.20 => {sys}/libgcrypt.so.20 (0x5)" "	libz.so.1 => {sys}/libz.so.1 (0x6)" "	libstdc++.so.6 => /lib/x86_64-linux-gnu/libstdc++.so.6 (0x7)" ;;
  mspice-emu-simavr) printf '%s\n' "	libelf.so.1 => {sys}/libelf.so.1 (0x8)" "	libz.so.1 => {sys}/libz.so.1 (0x6)" ;;
  verilator_bin) printf '%s\n' "	libstdc++.so.6 => /lib/x86_64-linux-gnu/libstdc++.so.6 (0x7)" "	libgcc_s.so.1 => /lib/x86_64-linux-gnu/libgcc_s.so.1 (0x9)" ;;
  unowned) printf '%s\n' "	libunowned.so.1 => {sys}/libunowned.so.1 (0xa)" ;;
  missing) printf '%s\n' "	libgone.so.3 => not found" ;;
esac
printf '%s\n' "$base"
"#
        ),
    );
    script(
        "patchelf",
        format!("echo \"$*\" >>'{}'\n", dir.join("patchelf.log").display()),
    );
    script(
        "dpkg-query",
        r#"if [ "$1" = -S ]; then
  case "$(basename "$2")" in
    libglib-2.0.so.0.9) echo "libglib2.0-0:amd64: $2" ;;
    libgcrypt.so.20.9) echo "libgcrypt20:amd64: $2" ;;
    libz.so.1.9) echo "zlib1g:amd64: $2" ;;
    libelf.so.1.9) echo "libelf1:amd64: $2" ;;
    *) echo "dpkg-query: no path found matching pattern $2" >&2; exit 1 ;;
  esac
  exit 0
fi
case "$3:$4" in
  *source*:libglib2.0-0) echo "glib2.0=2.72.4-0ubuntu2" ;;
  *source*:libgcrypt20) echo "libgcrypt20=1.9.4-3ubuntu3" ;;
  *source*:zlib1g) echo "zlib=1:1.2.11.dfsg-2ubuntu9" ;;
  *source*:libelf1) echo "elfutils=0.186-1build1" ;;
  *:libglib2.0-0) echo "2.72.4-0ubuntu2" ;;
  *:libgcrypt20) echo "1.9.4-3ubuntu3" ;;
  *:zlib1g) echo "1:1.2.11.dfsg-2ubuntu9" ;;
  *:libelf1) echo "0.186-1build1" ;;
esac
"#
        .to_string(),
    );
    script(
        "apt-get",
        r#"for arg; do
  case "$arg" in
    *=*) name=${arg%%=*}; version=${arg#*=}; touch "${name}_${version#*:}.dsc" ;;
  esac
done
"#
        .to_string(),
    );
}

/// Temporary repository with the package scripts and placeholder downloads.
struct Repo(PathBuf);

impl Repo {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("mspice-emu-pkg-{}-{tag}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("scripts")).unwrap();
        for script in ["package.sh", "package_zip.py", "bundle-libs.sh"] {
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
        fs::create_dir_all(dir.join("fpga")).unwrap();
        fs::write(dir.join("fpga/driver.cpp"), "driver\n").unwrap();
        fs::create_dir_all(dir.join("qemu/patches")).unwrap();
        fs::write(dir.join("qemu/patches/0001.patch"), "patch\n").unwrap();
        fs::write(
            dir.join(".gitignore"),
            "/downloads/\n/dist/\n/bin/\n/stubs/\n",
        )
        .unwrap();
        for (file, kind) in DOWNLOADS {
            let path = dir.join("downloads").join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            let magic = if kind == ELF { "\x7fELF " } else { "" };
            fs::write(&path, format!("{magic}{file}\n")).unwrap();
            if kind != FILE {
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
        stubs(&dir.join("stubs"));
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
            .env("MSPICE_EMU_DOC_ROOT", self.0.join("stubs/doc"))
            .env(
                "PATH",
                format!(
                    "{}:{}",
                    self.0.join("stubs/bin").display(),
                    std::env::var("PATH").unwrap()
                ),
            )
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
            "libs/libraries.md",
            "libs/libelf1.copyright",
            "libs/libgcrypt20.copyright",
            "libs/libglib2.0-0.copyright",
            "libs/zlib1g.copyright",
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
        "\x7fELF esp32/qemu/bin/qemu-system-xtensa\n"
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

/// R3 for the Windows package: the source packages of the Windows QEMU DLLs
/// (`scripts/build-qemu-windows.sh`) go to `upstream/windows/`; without
/// them the folder is not there.
#[test]
fn source_archive_has_the_windows_dll_sources_when_built() {
    let r = Repo::new("winsrc");
    ok(&r.package());
    let dir = unpack(&r.dist(&format!("{SOURCE}.zip")), "without");
    assert!(!dir.join(SOURCE).join("upstream/windows").exists());
    let sources = r.0.join("downloads/esp32/qemu-win-sources");
    fs::create_dir_all(&sources).unwrap();
    for file in ["libslirp-4.8.0.tar.gz", "mingw-glib2-2.80.0-1.fc41.src.rpm"] {
        fs::write(sources.join(file), format!("{file}\n")).unwrap();
    }
    ok(&r.package());
    let dir = unpack(&r.dist(&format!("{SOURCE}.zip")), "with");
    let windows = dir.join(SOURCE).join("upstream/windows");
    assert_eq!(
        listing(&windows),
        ["libslirp-4.8.0.tar.gz", "mingw-glib2-2.80.0-1.fc41.src.rpm"]
    );
    assert_eq!(
        fs::read_to_string(windows.join("libslirp-4.8.0.tar.gz")).unwrap(),
        "libslirp-4.8.0.tar.gz\n"
    );
    let readme = fs::read_to_string(dir.join(SOURCE).join("README.md")).unwrap();
    assert!(readme.contains("`upstream/windows/`"), "{readme}");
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

#[test]
fn libraries_are_bundled_with_run_paths_licences_and_sources() {
    // R8: libraries beyond glibc, libstdc++ and libgcc go to emulators/lib/;
    // R3: their licence texts and source packages come along.
    let r = Repo::new("libs");
    ok(&r.package());
    let top = unpack(&r.dist(&format!("{NAME}.zip")), "libs").join(NAME);
    assert_eq!(
        fs::read_to_string(top.join("emulators/lib/libglib-2.0.so.0")).unwrap(),
        "libglib-2.0.so.0\n"
    );
    assert_eq!(
        fs::read_to_string(top.join("licenses/libs/zlib1g.copyright")).unwrap(),
        "copyright of zlib1g\n"
    );
    let table = fs::read_to_string(top.join("licenses/libs/libraries.md")).unwrap();
    for row in [
        "| `libelf.so.1` | libelf1 | 0.186-1build1 | elfutils 0.186-1build1 |",
        "| `libgcrypt.so.20` | libgcrypt20 | 1.9.4-3ubuntu3 | libgcrypt20 1.9.4-3ubuntu3 |",
        "| `libglib-2.0.so.0` | libglib2.0-0 | 2.72.4-0ubuntu2 | glib2.0 2.72.4-0ubuntu2 |",
        "| `libz.so.1` | zlib1g | 1:1.2.11.dfsg-2ubuntu9 | zlib 1:1.2.11.dfsg-2ubuntu9 |",
    ] {
        assert!(table.contains(row), "{row} missing:\n{table}");
    }
    assert_eq!(table.lines().filter(|l| l.starts_with("| `")).count(), 4);
    // Run paths: programs point to emulators/lib, libraries to themselves.
    let log = fs::read_to_string(r.0.join("stubs/patchelf.log")).unwrap();
    let mut lines: Vec<String> = log
        .lines()
        .map(|line| line.replace(&format!("{}/", std::env::temp_dir().display()), ""))
        .map(|line| {
            // Temporary stage folder: keep the part below the package folder.
            line.split_once(&format!("{NAME}/"))
                .map_or(line.clone(), |(head, tail)| {
                    format!(
                        "{} {tail}",
                        head.split(' ').take(2).collect::<Vec<_>>().join(" ")
                    )
                })
        })
        .collect();
    lines.sort();
    assert_eq!(
        lines,
        [
            "--set-rpath $ORIGIN emulators/lib/libelf.so.1",
            "--set-rpath $ORIGIN emulators/lib/libgcrypt.so.20",
            "--set-rpath $ORIGIN emulators/lib/libglib-2.0.so.0",
            "--set-rpath $ORIGIN emulators/lib/libz.so.1",
            "--set-rpath $ORIGIN/../../../lib emulators/esp32/qemu/bin/qemu-system-xtensa",
            "--set-rpath $ORIGIN/../../../lib emulators/verilator/install/bin/verilator_bin",
            "--set-rpath $ORIGIN/../lib emulators/simavr/mspice-emu-simavr",
            "--set-rpath $ORIGIN/emulators/lib mspice-emu",
        ]
    );
    // Not shipped: the list for the source archive.
    assert!(!top.join("licenses/libs/sources.txt").exists());
    let src = unpack(&r.dist(&format!("{SOURCE}.zip")), "libsrc").join(SOURCE);
    let mut sources: Vec<String> = listing(&src.join("upstream/libs"));
    sources.sort();
    assert_eq!(
        sources,
        [
            "elfutils_0.186-1build1.dsc",
            "glib2.0_2.72.4-0ubuntu2.dsc",
            "libgcrypt20_1.9.4-3ubuntu3.dsc",
            "zlib_1.2.11.dfsg-2ubuntu9.dsc",
        ]
    );
}

/// Runs `bundle-libs.sh` with the stubs on one program named `program`.
fn bundle(r: &Repo, program: &str) -> Output {
    let prog = r.0.join("work/bin").join(program);
    fs::create_dir_all(prog.parent().unwrap()).unwrap();
    fs::write(&prog, "\x7fELF\n").unwrap();
    Command::new("bash")
        .arg(r.0.join("scripts/bundle-libs.sh"))
        .arg(r.0.join("work/lib"))
        .arg(r.0.join("work/licenses"))
        .arg(&prog)
        .current_dir(&r.0)
        .env("MSPICE_EMU_DOC_ROOT", r.0.join("stubs/doc"))
        .env(
            "PATH",
            format!(
                "{}:{}",
                r.0.join("stubs/bin").display(),
                std::env::var("PATH").unwrap()
            ),
        )
        .output()
        .unwrap()
}

#[test]
fn missing_or_unowned_library_stops() {
    let r = Repo::new("badlib");
    let out = bundle(&r, "missing");
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        format!(
            "bundle-libs: {} needs libgone.so.3, not found on the build host\n",
            r.0.join("work/bin/missing").display()
        )
    );
    let out = bundle(&r, "unowned");
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        format!(
            "bundle-libs: libunowned.so.1 ({}): no Debian package owns it\n",
            r.0.join("stubs/sys/libunowned.so.1").display()
        )
    );
}

#[test]
fn base_system_libraries_stay_out() {
    // glibc, libstdc++, libgcc: from the system (R8).
    let r = Repo::new("baselib");
    let out = bundle(&r, "verilator_bin");
    ok(&out);
    assert_eq!(listing(&r.0.join("work/lib")), Vec::<String>::new());
    assert_eq!(
        fs::read_to_string(r.0.join("work/licenses/sources.txt")).unwrap(),
        ""
    );
}
