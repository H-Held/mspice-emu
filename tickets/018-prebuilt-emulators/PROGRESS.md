# 018 - Progress

Large ticket, done in steps on this branch.

## Steps

| Step | Requirements | State |
|---|---|---|
| 1 | R7 program lookup next to the executable | done |
| 2 | R10 ESP32-S3 ROM: download, SHA-256, cache, `ESP32S3_ROM_PATH` | done |
| 3 | R1, R3, R5, R6 Linux package script, licences, source archive, `manifest.json` | done (script and tests; run with real downloads: CI YAML, step 7) |
| 4 | R8 Linux binaries for Ubuntu 22.04 (QEMU features, bundled `lib/`) | done (script and tests; full package run on 22.04: CI YAML, step 7) |
| 5 | R9 RTL system requirement in `list-targets` and docs | done |
| 6 | R1 Windows package (`package.ps1`, QEMU MinGW cross build) | open, needs Windows CI |
| 7 | R4 `THIRD_PARTY.md` column "Used as"; CI YAML for Henry | done (YAML `package-job.yml` waits for Henry: `.github/` is protected) |

## Step 1 (2026-12-11)

- `bridge/src/paths.rs`: `resolve` (package `<exe dir>/emulators/<path>`,
  else `downloads/<path>`), `in_package`, `cache_dir`. Used for spawning,
  availability, `require_files`, QEMU `-L`, Renode deps file, Verilator
  program and stamp. Error texts keep the `downloads/` path (no test change).
- RTL model cache: user cache folder when Verilator comes from a package.
- Tests: `paths::tests` (unit), `cli/tests/avr.rs`
  `package_layout_is_found_from_any_directory` (all platforms; fails without
  the change: `not built`) and `package_runs_blink_from_another_directory`
  (Linux, real bridge: same edges as the repository run).
- `docs/PACKAGE.md`, README link.

## Step 2 (2026-12-11)

- `bridge/src/rom.rs`: order `ESP32S3_ROM_PATH` (checked, copied into the
  cache), QEMU build, cache, download with the system `curl`; temporary file
  per call, rename after the hash check; own SHA-256 (no new dependency, FIPS
  test vectors). New code `EMU028` (`Error::Rom`).
- ROM SHA-256 `b5c7090c...59913` from the pinned tag
  `esp-develop-9.2.2-20261109` (raw file, 393 216 bytes). Test
  `built_rom_has_the_pinned_hash` (`cli/tests/esp32.rs`, CI emulator job)
  compares it with the ROM of the source build.
- QEMU gets `-L <rom folder> -L <QEMU data folder>`. The ROM is no longer a
  condition for `available` (it comes at the first start).
- Tests `bridge/tests/rom.rs` (9): vectors, env right and wrong, build ROM,
  download once, wrong download, network error, no cache folder, parallel
  starts (found a shared part file of threads; now unique per call).

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-11 | download with the system `curl`, no HTTP crate | no new dependency and licence check; `curl` is on Linux, macOS and Windows 10+ |
| 2026-12-11 | own SHA-256 in `rom.rs` | same reason; checked with the FIPS 180-4 vectors |
| 2026-12-11 | new error code `EMU028` | R10 asks for one clear error line; no existing code fits |
| 2026-12-11 | ROM source = raw file of the pinned QEMU tag | same version as `scripts/build-qemu.sh`; hash checked against the build in CI |

## Step 5 (2026-12-11)

- `Target::tools` (system programs in `PATH`), `missing_tools_in`,
  `missing_tools`; `status()` returns `needs <programs>` when a built target
  misses one (`String` instead of `&'static str`). `rtl_verilator`: `perl`,
  `make`, `g++`; its start stops with `EMU009` naming the first missing one.
- Tests: `bridge/tests/target.rs` `rtl_names_missing_system_programs`,
  `cli/tests/avr.rs` `list_targets_names_missing_rtl_programs` (package copy,
  `PATH` with and without the three programs).
- `cli/README.md`, `docs/PACKAGE.md`.

## Test change TC-018-1 (2026-12-11)

CI of 482b461 failed: `rom` was Linux-only (macOS/Windows did not compile),
the ROM was looked up before the flash image check, and two esp32 tests
expected the ROM as a build file. Fixes: `rom` on every platform, flash
image checked first; TC-018-1 (`docs/TEST_CHANGES.md`): `missing_rom_is_emu028`,
`list_targets_status_follows_the_build`. Proof: ROM back in `needs` and
`ESP32S3_ROM_PATH` ignored: both tests fail. The second mutation ran the real
download (curl, raw file of the tag): SHA-256 matched the pinned value; the
cache folder was removed afterwards.

## Step 3 (2026-12-11)

- `scripts/package.sh` (Linux x86_64) with `scripts/package_zip.py` (zip and
  `manifest.json`; Python because `zip` is not installed everywhere and the
  bytes must not depend on its version). Layout in `docs/PACKAGE.md`.
- Tests `cli/tests/package.rs` (6, Linux): contents and modes, no ROM / `_dbg` /
  `mspice-rtl` / compiler / ESP-IDF / build folders, licences, manifest hashes
  and sizes, source archive (repository and upstream archives, no downloads),
  same bytes twice and `sha256sum -c`, missing input, dirty tree and wrong
  tag, damaged file found through the manifest. Mutation: ROM filter removed
  or manifest skipped: the tests fail.
- Not yet run with real downloads (only avr is built locally); the CI job of
  step 7 builds everything and runs the package.

## Decisions (step 3)

| When | What | Why |
|---|---|---|
| 2026-12-11 | archive has one top folder `mspice-emu-<version>-<platform>/`; `manifest.json` in it | as the Studio and MSpice archives (MSpice#077); unpacking never spills files |
| 2026-12-11 | platform name `x86_64-unknown-linux-gnu` | Rust target name, as MSpice#077 |
| 2026-12-11 | all Espressif ROM images (`esp32*_rom*.bin`) left out, not only the ESP32-S3 one | same open terms for every Espressif ROM; QEMU needs only the ESP32-S3 one, which comes by download |
| 2026-12-11 | Renode licences: its own `licenses/` folder ships unchanged, `licenses/README.md` points to it | Renode portable brings the texts of its bundled parts |
| 2026-12-11 | source archive = `git archive HEAD` plus the unchanged upstream archives; Renode not included | GPL/LGPL need source; Renode is MIT (no source duty) |
| 2026-12-11 | written offer text in `licenses/SOURCE.md` (three years, by issue) `(assumed)` | R3 asks for a written offer; the wording is a legal promise by Henry: ask him |
| 2026-12-11 | libraries the shipped programs load (for example libelf of `mspice-emu-simavr`) and their sources: step 4 (R8) | R8 bundles them in `lib/` with licence texts |

## Step 4 (2026-12-11)

- `scripts/build-qemu.sh`: `--without-default-features --enable-tcg
  --enable-gcrypt --enable-slirp --disable-install-blobs`; ROM copied from
  `pc-bios/` (dev builds). Measured in `ubuntu:22.04`: the build links
  libgcrypt, libgpg-error, zlib and glibc; QEMU starts `-M esp32s3` with only
  the ROM folder; the copied ROM has the pinned SHA-256. Without slirp the
  fork does not compile (`net/slirp.c` needs `libslirp.h`); Ubuntu 22.04 needs
  `python3-tomli` (Python 3.10).
- `scripts/bundle-libs.sh`: libraries into `emulators/lib/`, `$ORIGIN` run
  paths, Debian copyright files, `licenses/libs/libraries.md`, list of source
  packages. Called by `package.sh` for every ELF program outside Renode;
  sources go to `upstream/libs/` of the source archive (`apt-get source`).
- Checked for real in `ubuntu:22.04`: `bundle-libs.sh` on the minimal QEMU
  bundles exactly libgcrypt, libgpg-error, zlib; a fresh container loads them
  from `emulators/lib/` (`LD_DEBUG=libs`); `apt-get source` with deb-src
  fetches `zlib`.
- Tests `cli/tests/package.rs` (now 9): stand-ins for `ldd`, `patchelf`,
  `dpkg-query`, `apt-get`; bundled files, run paths, licence rows, source
  packages, base libraries left out, missing and unowned library.

## Decisions (step 4)

| When | What | Why |
|---|---|---|
| 2026-12-11 | build host Ubuntu 22.04 for the package (CI job `ubuntu-22.04`) | glibc of the build host is the minimum; R8 names 22.04 |
| 2026-12-11 | licence texts of bundled libraries = Debian `copyright` files; sources = Debian source packages | they are the exact licence and source of the shipped binaries |
| 2026-12-11 | slirp stays enabled | the fork compiles `net/slirp.c` unconditionally; the minimal build does not link libslirp dynamically |

## Step 7 (2026-12-11)

- `THIRD_PARTY.md`: "Used as" says per row "shipped in the package" for
  QEMU, simavr, libelf, Renode, Verilator; new rows libgcrypt/libgpg-error
  and zlib (bundled); the Verilator note names only `mspice-rtl` as never
  shipped (R4).
- Found while writing the R2 check: the RTL driver `fpga/driver.cpp` was
  read relative to the working directory, so a package started elsewhere
  stopped with `EMU009 cannot start 'fpga/driver.cpp'` (R7 gap of step 1).
  Fix: `paths::resolve_source` (package `emulators/fpga/driver.cpp`),
  `package.sh` ships the driver. Test `rtl.rs`
  `package_builds_blink_from_another_directory` (speed_medium): fails without
  the fix (EMU009), passes with it (local Verilator 5.054 build).
- `cli/tests/package_run.rs` (R2, 5 tests, `#[ignore]`): unpacked package,
  every target `available`, blink of atmega328p, esp32s3 (offline with
  `ESP32S3_ROM_PATH`), stm32f4/g0, rtl_verilator from an empty folder.
- `tickets/018-prebuilt-emulators/package-job.yml`: proposed CI job for
  Henry (Ubuntu 22.04 build, package, `sha256sum -c`, R2 tests in a fresh
  `ubuntu:22.04` container with `--network none`, artefact upload).
- Open: the first real package run (CI job once Henry adds it).

## Step 6 (2026-12-11): Windows package

- `scripts/build-qemu-windows.sh`: cross build of `qemu-system-xtensa.exe`
  (MinGW-w64, pinned Fedora 41 container) through `scripts/build-qemu.sh`
  (new switch `MSPICE_QEMU_CROSS`; `--disable-fdt`). libslirp 4.8.0 built
  from its pinned source (Fedora has no MinGW package). DLLs copied
  transitively next to the program; licence files, `libraries.md` and the
  Fedora source packages written.
- `bridge/src/qemu.rs`: on Windows the program is `qemu-system-xtensa.exe`
  and the QEMU log goes to `NUL` (unit tests for both).
- `scripts/package.ps1`: the Windows package (QEMU, Renode, examples,
  licences incl. `licenses/qemu-dlls/`, manifest, `SHA256SUMS` line), same
  checks as `package.sh` (clean tree, tag, missing input names the script).
  `cli/tests/package_windows.rs` (5 tests, need PowerShell; checked here with
  `pwsh` 7.4 in a container): contents and manifest, same bytes, missing
  download, dirty tree and wrong tag, other systems refused.
- `scripts/package.sh`: Windows DLL sources into `upstream/windows/` of the
  source archive (test `source_archive_has_the_windows_dll_sources_when_built`,
  with negative case).
- Checked under Wine 11.11 (no Windows machine here): `mspice-emu.exe
  list-targets` (`x86_64-pc-windows-gnu`) in the package layout shows
  `esp32s3 available`; the cross-built QEMU with only its bundled DLLs boots
  `blink` with the bridge object (`-D NUL` and `-D /dev/null`), first ROM
  UART byte on the line protocol after 10 s.
- `package-job.yml`: jobs `qemu-windows` (Linux cross build) and
  `package-windows` (windows-2025) proposed for Henry.
- `docs/PACKAGE.md` Windows section, `THIRD_PARTY.md` rows (libslirp, MinGW
  libraries, QEMU Windows build).

## Decisions (step 6)

| Date | Decision | Reason |
|---|---|---|
| 2026-12-11 | QEMU for Windows cross-built on Linux (MinGW-w64, Fedora container), not with MSYS2 on Windows | pinned, reproducible container; same script as the Linux build; Fedora ships licence files and source RPMs per DLL |
| 2026-12-11 | libslirp 4.8.0 from source | no MinGW package in Fedora; the fork needs it |
| 2026-12-11 | `--disable-fdt` for the Windows build | no device trees for xtensa; avoids fetching dtc with git |
| 2026-12-11 | DLLs next to the `.exe`, no `PATH` change | Windows loads from the program folder first |
| 2026-12-11 | Windows package without simavr and Verilator | R1 table: atmega328p and rtl_verilator are not offered on Windows |

## Merge of dev with 021 (ESP32) and 023 (upload) (2026-12-11)

| Date | Decision | Reason |
|---|---|---|
| 2026-12-11 | `qemu::Chip` of 021 kept; new field `rom_download`: ESP32-S3 finds its ROM through `crate::rom` (R10), ESP32 keeps its fetched ROMs; all `-L` folders through `paths::resolve` | both behaviours in one start path; the package finds the data next to the program |
| 2026-12-11 | 018's error variant `Rom` (EMU028) renamed `RomImage`; 023's `Rom` (EMU053, ROM bootloader) unchanged | both tickets added a variant of that name; codes and texts unchanged |
| 2026-12-11 | `curl` removed from the container package list of `build-qemu-windows.sh` | not used there (libslirp is fetched by `scripts/fetch.sh` on the host); the hygiene check HYG008 of dev flags the word |
| 2026-12-11 | ESP32 (classic) in the package: own ticket 043 | its ROMs are not shipped and `fetch-esp32-rom.sh` is not in the package |

Checked after the merge: QEMU rebuilt with the merged `build-qemu.sh`
(Ubuntu 22.04 container, without blobs): `tests/esp32.rs` 50 passed (ESP32
and ESP32-S3, upload); workspace without emulator downloads 314 passed, the
avr, rtl and stm32 failures are EMU008 only; `package_windows` 5 passed;
fmt, Docker clippy 1.100: 0.
Windows QEMU rebuilt after the merge (hooks of 021 and 023 cross-compile
with MinGW-w64); under Wine 11.11 both `-M esp32s3` and `-M esp32` (ROMs
with `-L`) boot `blink` with the bridge object and report the first ROM UART
byte.

## TC-018-2 (2026-12-11)

The Windows CI of `d1bd7f5` failed in seven esp32 tests: they create a fake
`downloads/esp32/qemu/bin/qemu-system-xtensa` and expect that path in
`EMU008`, but on Windows the program is now `qemu-system-xtensa.exe` (R1).
The test constant `PROGRAM` in `cli/tests/esp32.rs` follows the system
(`.exe` on Windows only); Linux and macOS expectations are unchanged.
