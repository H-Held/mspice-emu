# 022 - Progress

Updated: 2026-12-11 UTC

## State

- R1 done: `bridge/data/esp32-modules.txt` (20 modules), `bridge/src/module.rs`, `mspice-emu modules [--json]`, `EMU041`.
- R2 code done: `serve --module`: flash image padded with 0xFF to module flash (temp copy), `-m <n>M` PSRAM, octal: `-global ssi_psram.is_octal=true`; `EMU042` module/target, `EMU043` image larger than module flash. Live check open.
- R3, R5 done: `mspice-emu mem <elf> --module <m> [--map] [--partitions] [--json]`; used bytes equal `idf.py size` (esp-idf-size 2.4.0) on blink for esp32 and esp32s3 (checked by hand, 0 bytes off). `EMU040`, `EMU044`, `EMU011` (not an Xtensa ELF / not for chip).
- R4 bridge side done: `mspice-mem v1 ...` lines on UART0 parsed by the QEMU adapter; report at the end of `serve` when `--module` or `--mem-report <file>` given.

## Next step

- Firmware component `mspice_mem` + example, build, live tests (C3, C4, C7, C8).
- CLI tests, docs, CHANGELOG.

## Decisions and assumptions

- See SUMMARY.md at merge.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p mspice-emu-bridge --lib` | 60 passed |
