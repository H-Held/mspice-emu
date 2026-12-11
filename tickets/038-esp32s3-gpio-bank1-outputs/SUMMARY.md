# 038 - Summary

- Result: done. GPIO32 to GPIO48 of the ESP32-S3 give `edge` messages as
  plain outputs; `GPIO_OUT1`, `GPIO_ENABLE1` (W1TS/W1TC) and `GPIO_IN1`
  read back the modelled state; EN low reports them low; the missing
  GPIO22 to GPIO25 are never reported.
- Merged into: dev (by the main session)
- Version impact: Z
- Last complete progress: this branch, `tickets/038-esp32s3-gpio-bank1-outputs/SUMMARY.md`

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-11 | New patch `qemu/patches/0007-esp32s3-gpio-bank1.patch` instead of the hint patch or a change of 0001 | Since emu#021 (patch 0006) the generic GPIO model has the bank 1 registers, refresh and reset; the hint (written before) would duplicate them. Only the ESP32-S3 offsets were missing. A separate patch keeps 0001 and 0006 unchanged and lets 040 build on it. |
| 2026-12-11 | Pin mask `pin_mask` in the GPIO model; ESP32-S3: all pins below 49 except GPIO22 to GPIO25 | R3. Without it a firmware that sets bit 22 of `GPIO_ENABLE`/`GPIO_OUT` gave `edge ... 22`, and the bridge ended the session (unknown pin `GPIO22`; checked against the old build: the test run closed without `stopped`). The ESP32 (classic) keeps mask 0 (all pins): no change there, as the ticket says. |
| 2026-12-11 | Writes to `GPIO_OUT1`/`GPIO_ENABLE1` keep all 32 bits (no mask to the 22 bits of the register) | Reads return what the firmware wrote; pins above GPIO48 do not exist and are never reported. ESP-IDF writes only valid bits. |
| 2026-12-11 | Test firmware `examples/esp32s3/gpio_bank1` (GPIO36, GPIO40, GPIO48, register read-back on UART0 with `esp_rom_printf`, GPIO22 write) | One image covers C1 to C5; built by `scripts/build-examples-esp32.sh` like the other examples (CI cache key covers `examples/esp32s3/**`). |

## Rejected approaches

- Apply the hint patch: it re-adds fields and code that 0006 already has
  (would not apply on `dev`).

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release --locked -p mspice-emu --test esp32 -- bank1` (old QEMU build without 0007) | 2 failed: session closed (GPIO22) |
| `cargo test --release --locked -p mspice-emu --test esp32` | ok. 54 passed |
| `cargo test --workspace --release --locked -- --skip speed_medium` | all ok |
| `cargo fmt --all --check`, clippy 1.100 in Docker | clean |

## Test changes

None.

## Not verified, open points

- The ESP32 (classic) has the same hole for its missing pins (GPIO20,
  GPIO24, GPIO28 to GPIO31): a write there would also end the session.
  Not changed (ticket: no change on the ESP32); a mask like the one here
  would fix it.
