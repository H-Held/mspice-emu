# 018 - Progress

Large ticket, done in steps on this branch.

## Steps

| Step | Requirements | State |
|---|---|---|
| 1 | R7 program lookup next to the executable | done |
| 2 | R10 ESP32-S3 ROM: download, SHA-256, cache, `ESP32S3_ROM_PATH` | open |
| 3 | R1, R3, R5, R6 Linux package script, licences, source archive, `manifest.json` | open |
| 4 | R8 Linux binaries for Ubuntu 22.04 (QEMU features, bundled `lib/`) | open |
| 5 | R9 RTL system requirement in `list-targets` and docs | open |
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
