# 038 - Progress

Updated: 2026-12-11 19:45 UTC

## State

Patch `qemu/patches/0007-esp32s3-gpio-bank1.patch`, firmware
`examples/esp32s3/gpio_bank1`, tests `cli/tests/esp32/bank1.rs` (C1 to C5)
green against the patched QEMU.

## Next step

Full esp32 test file, SUMMARY, CHANGELOG, merge of `dev`.

## Decisions and assumptions

- 2026-12-11: new patch 0007 instead of the hint patch: since emu#021 the
  bank 1 code is in the generic model (0006); only the ESP32-S3 offsets
  and a pin mask are missing.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release --locked -p mspice-emu --test esp32 -- bank1` | 5 passed |

## Test changes

None.

## Open problems

- None.
