# 014 - Summary

- Result: done. `simavr/bridge.c` `elf_device`: name bounded by the section end; test `elf_device_name_without_nul_is_emu011`.
- Merged into: `dev`
- Version impact: Z
- Last complete progress: commit `9c1e54d`, `tickets/014-simavr-deviceinfo-bound/PROGRESS.md`

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-11 | no NUL up to the section end -> `not_valid()` (EMU011 bad-firmware text) | R2: the existing bad-firmware error |

## Rejected approaches

- None.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release --locked --test avr` | 16 passed (new test failed before the fix: name read past the section) |
| CI `ticket/014-simavr-deviceinfo-bound` | green: Linux, macOS, Windows, emulators, deny |

## Test changes

None (new tests only).

## Open points

None.
