# 044 - Summary

- Result: done. A write to the output or enable bits (also W1TS/W1TC) of
  GPIO24 or GPIO28 to GPIO31, which the ESP32 does not have, gives no
  `edge` and does not end the session; real pins behave as before.
- Merged into: dev (by the main session)
- Version impact: Z
- Last complete progress: this branch, `tickets/044-esp32-missing-pin-write/SUMMARY.md`

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-11 | New patch `qemu/patches/0011-esp32-missing-pins.patch`, only sets `pin_mask` of patch 0007 (emu#038) in the ESP32 machine | Same approach as 038 (ticket). The mask field and its check in the refresh loop come from 0007; adding them again would collide with 0007. Number 0011, not 0010: 0007 to 0009 are taken by 038 to 040, and 028 (in work, not pushed) may add 0010. Gaps in the numbering are harmless (`build-qemu.sh` applies `*.patch` in order). |
| 2026-12-11 | Branch merges `origin/ticket/038-esp32s3-gpio-bank1-outputs` | 0011 needs 0007; 038 was pushed and about to be merged into dev. Once 038 is on dev the merge adds nothing new. |
| 2026-12-11 | Mask: pins 0 to 39 except GPIO24 and GPIO28 to GPIO31 | Same set as `ESP32.pins` in `bridge/src/qemu.rs` (ESP-IDF `SOC_GPIO_VALID_GPIO_MASK`). GPIO20 stays: ESP-IDF counts it valid and the bridge knows it (038's note listed it as missing; the bridge pin list decides). |
| 2026-12-11 | Test firmware `examples/esp32/missing_pins` (GPIO4, GPIO33 outputs; missing pins through every register; GPIO4 toggles every 10 ms) | One image covers R1, R2 and the edge case (all bits of `GPIO_OUT` and `GPIO_OUT1`); built by `scripts/build-examples-esp32.sh` like the other ESP32 examples. |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test -p mspice-emu --test esp32 missing_pins` with a QEMU build without 0011 | 2 failed: session ends at the first `advance` after the writes |
| `cargo test -p mspice-emu --test esp32 missing_pins` | ok. 2 passed |
| `cargo test --release --locked -p mspice-emu --test esp32` (before merging dev) | ok. 56 passed |
| same, after merging `origin/dev` (038, 039, 040, 022; QEMU rebuilt with 0001 to 0009, 0011) | 72 of 73 passed; `mem::mem_equals_idf_size` fails locally only: the host cannot run the ESP-IDF Python venv (`No module named esp_idf_size`, venv made in a container); unrelated to this ticket, CI runs it |
| `cargo test --workspace --release --locked -- --skip speed_medium` (before and after the merge) | all ok |
| `cargo fmt --all --check`, clippy 1.100 in Docker (before and after the merge) | clean |

## Test changes

None.

## Not verified, open points

- None.
