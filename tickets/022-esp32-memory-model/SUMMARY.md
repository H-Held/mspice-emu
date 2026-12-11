# 022 - Summary

Result: complete. Module table and `mspice-emu modules` (R1), `serve --module`
with module flash and PSRAM in QEMU (R2), `mspice-emu mem` static report equal
to `idf.py size` (R3), runtime heap/stack report from the `mspice_mem`
component (R4), `EMU040` app overflow (R5). Docs: `docs/memory.md`.
No QEMU patch needed (`-m`, `-global ssi_psram.is_octal=true` exist).
Last complete PROGRESS.md: commit c41218b.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-11 | Module per endpoint = `serve --module <name>`; MSpice's `[[endpoint]]` can pass it later | The emu endpoint is configured by its command line; the co-simulation file is MSpice's (no change there) |
| 2026-12-11 | Module names lower case, exact match, 20 variants (WROOM-32E, WROVER-E, S3-WROOM-1, S3-MINI-1) | Data from Espressif datasheets; one line per new module |
| 2026-12-11 | Flash: image padded with 0xFF to module size in a temp copy (removed after QEMU ended) | QEMU picks the flash chip (JEDEC size) by file size; image file stays unchanged |
| 2026-12-11 | ESP32 8 MiB PSRAM modules run with 4 MiB | QEMU's ESP32 machine caps at 4 MiB; the ESP32 maps 4 MiB, himem not modelled. Documented |
| 2026-12-11 | `mem` needs the link map (`<name>.map`) and binary partition table next to the ELF (`--map`, `--partitions` override) | `idf.py size` accounts from the map (regions, sections without inputs); ELF alone cannot match it 0 bytes. Accounting reimplemented from esp-idf-size 2.4.0 behaviour (Apache-2.0, no code copied); a test compares both |
| 2026-12-11 | App image size: `<name>.bin` next to the ELF, else sum of loaded ELF sections | The .bin is what is flashed (ESP-IDF's own size check uses it) |
| 2026-12-11 | Not an ELF: `EMU011` `firmware '<path>' not found or not an Xtensa ELF`; ELF of other chip `... is not for <chip>` | C9 asks for the existing ELF read error; pattern of EMU011 (AVR) / EMU019 (ARM) |
| 2026-12-11 | New codes `EMU042` (module vs target), `EMU043` (image larger than module flash), `EMU044` (map/partition table) | In the reserved range EMU040-049 |
| 2026-12-11 | Runtime data channel: firmware prints `mspice-mem v1 ...` on UART0 from an ESP-IDF idle hook (`examples/components/mspice_mem`); QEMU adapter parses UART0 | No QEMU change, same firmware works on a board; "standard ESP-IDF hooks" read as idle hook + ESP-IDF high-water APIs |
| 2026-12-11 | Report printed only with `--module` or `--mem-report <file>` (JSON) | Existing tests and tools expect no extra stdout after a run |
| 2026-12-11 | "drop" = heap high-water at `mspice_mem_start()` minus at the end | ESP-IDF start-up has a 32 KiB transient before app_main; C7 measures what the app takes |

## Rejected approaches

- QEMU MMIO mailbox for the report: needs a patch, firmware would fault on a board.
- ELF-only `mem`: alignment-only sections (`.iram0.text_end`, `.noinit`) make it differ from `idf.py size`.

## Tests

| Command | Result |
|---|---|
| `cargo test --release -p mspice-emu-bridge --lib` | see final run below |
| `cargo test --release -p mspice-emu --test esp32 mem::` | 13 passed (needs downloads; C5 needs ESP-IDF's Python env) |

New: unit tests in `bridge/src/module.rs`, `bridge/src/mem/*`, `bridge/src/qemu.rs`;
`cli/tests/esp32/mem.rs` (fast: C1, C2, C9, EMU042, EMU043, arguments;
speed_medium: C3, C4, C5, C6, C7, C8, C10, octal/quad, ESP32).

## Test changes

- TC-022-1: `cli/tests/cli.rs` `help_shows_every_command` expects the new help
  lines (`serve --module`/`--mem-report`, `modules`, `mem`); old lines
  unchanged. Required by R1, R3, R4. Record: `docs/TEST_CHANGES.md`, BOARD.

## Open points

- MSpice co-simulation file could carry `module` per endpoint (MSpice ticket, not here).
- CI cache key of the `emulators` job does not include `examples/components/` or `examples/mem.c` (protected workflow): a cached `mem` build is not rebuilt when only those change; the build script rebuilds incrementally anyway.

## Version impact

(Y)
