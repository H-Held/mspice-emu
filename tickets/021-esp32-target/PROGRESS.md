# 021 - Progress

Updated: 2026-12-11 14:10 UTC

## State

- Steps 1 to 5 done: bridge (`6b0df73`), ROM script (`552cdf5`), QEMU
  hooks and patch 0005 (`9166c2d`, `365228b`), examples and tests
  (`d5714c8`), docs. All 35 tests of `--test esp32` pass locally (16 for
  esp32, 76 s). Next: branch CI, then merge.
- Overlap emu#018: `build-qemu.sh` only got the two hook files in its copy
  lists; `qemu.rs`/`target.rs` restructured (struct `Chip`), whoever
  merges second integrates the ROM dir into `rom.rs`.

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

Push, watch the branch CI (Emulators job), then SUMMARY and merge.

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

## Decisions (more)

- 2026-12-11: ESP32 pins = ESP-IDF `SOC_GPIO_VALID_GPIO_MASK` (35 pins, no
  GPIO24, GPIO28 to GPIO31) instead of "GPIO0..39" in R1: same rule as the
  ESP32-S3 list (no pads that do not exist).
- 2026-12-11: GPIO34 to GPIO39 offer no mode (no GPIO input model, as on
  esp32s3); `out` gives the ticket text, `in` the general
  `mode 'in' not offered` text. Field name `pin` as in the ticket.
- 2026-12-11: own LEDC model for the ESP32 (high and low speed groups)
  instead of patching `misc.esp32.ledc`; own UART subclass instead of
  hooks in the base class (S3 and other chips unchanged).
- 2026-12-11: C5 ("wrong baud on the engine side") as engine-side decode
  of the TX line at a wrong baud (bytes differ), positive at the reported
  baud. The QEMU UART takes RX bytes, not bits, so a baud mismatch of the
  engine's input cannot corrupt bytes in the model.
- 2026-12-11: `examples/esp32/blink` also drives GPIO33 (GPIO_OUT1 path).
- 2026-12-11: ESP32 machine fixes in patch 0005, found by the tests: (1)
  a core reset by the other core (ESP-IDF starts the APP CPU so) went
  through a machine reset from the main loop at a host-time dependent
  point; events then depended on the step size and differed from run to
  run. Now reset alone at once, as on the ESP32-S3 machine (without its
  20 ms hold). (2) eFuse operations 100 us instead of 100 ms (the ROM
  polls; minutes under -icount). (3) Startup-only blocks without EMU017,
  as under the ESP32-S3 catch-all; RMT and PCNT keep it.
- 2026-12-11: no TX FIFO back pressure (as on esp32s3); tried, but the
  polling under -icount made every start about 10 s slower. Instead the
  bridge core queue is 1024 bytes (was 256; the ESP32 ROM banner is 325).
  Affects esp32s3 only in the limit of `EMU015`.
- 2026-12-11: flash image check reads the bootloader header at 0x1000 on
  the ESP32 (ESP-IDF layout), 0 on the ESP32-S3.
- 2026-12-11: CI cache for the ESP32 example images: proposal
  `ci-emulators-cache.yml` (workflow is protected); without it they are
  rebuilt in each run.

## Tests

| Command | Result (summary line) |
|---|---|
| fast suite `cargo test --workspace --release --locked -- --skip speed_medium --skip speed_slow` | all pass (`6b0df73`) |
| `cargo test --release -p mspice-emu --test esp32` (incl. speed_medium) | 35 passed, 76 s (`d5714c8`) |
| Docker clippy 1.100 `-D warnings` | clean (`d5714c8`) |

## Test changes

- TC-021-1: target list rows (esp32 added). TC-021-2: help line.

## Open problems
