# 021 - Progress

Updated: 2026-12-11 13:45 UTC

## State

Started. Worktree from `origin/dev` (`c343b02`). Plan below.

## Plan

1. Bridge: `esp32` target in `target.rs`; `qemu.rs` per chip (machine,
   pins, UART pins, flash chip ID, ROM files); input-only pins 34..39
   refused in `pinmap` with the ticket text (`P0010`).
2. ROM: `scripts/fetch-esp32-rom.sh` (pinned raw URLs of the QEMU tag,
   SHA-256, `downloads/esp32/rom/`), called by `fetch-esp32.sh`.
3. QEMU: new hooks (`mspice_esp32_ledc`, `mspice_esp32_uart`) and patch
   `0005` (classic GPIO offsets, OUT1/ENABLE1, IO_MUX map, LEDC and UART
   types in `hw/xtensa/esp32.c`).
4. Examples `examples/esp32/{blink,uart_echo}`, built by
   `build-examples-esp32.sh`.
5. Tests: `cli/tests/esp32/classic.rs` (module of `esp32.rs`, so the CI job
   `emulators` runs it), fast tests for target list, pinmap, flash image.

## Next step

Step 1.

## Decisions and assumptions

- 2026-12-11: ESP32 ROM (`esp32-v3-rom.bin`, `esp32-v3-rom-app.bin`) by
  `scripts/fetch.sh` with pinned URL and SHA-256 (R4, C6, C7), not from
  `ninja install`. Not committed. emu#018 (not merged) moves the ESP32-S3
  ROM into `bridge/src/rom.rs` (download at start, `ESP32S3_ROM_PATH`).
  Whoever merges second adds the ESP32 ROM to that mechanism.

## Overlap with emu#018

- emu#018 changes `scripts/build-qemu.sh` (configure, ROM copy),
  `bridge/src/qemu.rs`, `bridge/src/target.rs`, `cli/tests/esp32.rs`.
  This ticket keeps edits there small: hook file lists in
  `build-qemu.sh` only; ROM fetch in `fetch-esp32.sh` and a new script.

## Tests

| Command | Result (summary line) |
|---|---|

## Test changes

None yet.

## Open problems
