# 018 - Progress

Large ticket, done in steps on this branch.

## Steps

| Step | Requirements | State |
|---|---|---|
| 1 | R7 program lookup next to the executable | done |
| 2 | R10 ESP32-S3 ROM: download, SHA-256, cache, `ESP32S3_ROM_PATH` | done |
| 3 | R1, R3, R5, R6 Linux package script, licences, source archive, `manifest.json` | open |
| 4 | R8 Linux binaries for Ubuntu 22.04 (QEMU features, bundled `lib/`) | open |
| 5 | R9 RTL system requirement in `list-targets` and docs | done |
| 6 | R1 Windows package (`package.ps1`, QEMU MinGW cross build) | open, needs Windows CI |
| 7 | R4 `THIRD_PARTY.md` column "Used as"; CI YAML for Henry | open |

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
