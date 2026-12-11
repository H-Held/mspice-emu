# 028 - Summary

- Result: message `power` (MSpice DRAFT.md 9.14) from all endpoints with a
  CPU: simavr (ATmega328P), Renode (STM32F4, STM32G0), QEMU (ESP32-S3,
  ESP32), scripted target. Endpoint sends `power` only when agreed, holds a
  change after the horizon with its time. Example firmware and trace tests
  per target; `docs/power.md`.
- Merged into: `ticket/028-power-state-events` (origin/dev merged in);
  not pushed.
- Version impact: Y
- Last complete progress: commit `a33a129`, `tickets/028-power-state-events/PROGRESS.md`

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-11 | simavr and Renode always report changes, the endpoint drops them without agreed `power`; QEMU reports only after the line command `power 1` | one filter in the endpoint; WAITI of the FreeRTOS idle task comes every tick and would stop every run |
| 2026-12-11 | Reset state (`t` 0) comes from the Rust adapter (`LineChild::report_first`), not from the emulator | the first stop of every emulator run stays unchanged (older tests, `ready` handshake) |
| 2026-12-11 | `clock_hz` only on running states (`active`, `run`); missing when not modelled (ESP32, STM32 on HSE) | DRAFT 9.14 makes it optional; never invent a value |
| 2026-12-11 | `rtl_verilator` offers no `power` | no CPU |
| 2026-12-11 | simavr: SE bit ignored, peripherals keep running in all sleep modes | simavr limits; time of the state = cycle of SLEEP |
| 2026-12-11 | Renode: PWR/RCC from bus write watchpoints, CPU stays 16 MIPS; WFI time from the executed instructions | Renode has no PWR model and calls the WFI hook at the next quantum (100 us) |
| 2026-12-11 | ESP32-S3: only WAITI idle/active and the CPU clock; no light/deep sleep | Espressif QEMU has no RTC_CNTL sleep, `esp_light_sleep_start` would hang; C3 checked with WAITI and the clock change |
| 2026-12-11 | ESP32-S3 clock registers keep reading reset values; the clock is shadowed from the writes (field taken when it differs from reset; source also when no divider changed) | changing reads would change the boot path of ESP-IDF (PLL setup) in all tests |
| 2026-12-11 | Only core 0 reported (domain `cpu`) | one CPU domain in the draft examples; APP core mostly idle |
| 2026-12-11 | Trace files in `cli/tests/traces/*.power`, text lines | emu#012 trace format not implemented yet |
| 2026-12-11 | `mspice_emu_power` added to hook ABI 1 without a new number | additive, like the inputs of emu#023 |
| 2026-12-11 | Radio states (R2 `radio`) not reported | 024 to 027 have no radio state in the emulators yet |

## Rejected approaches

- Renode `AddHookAtWfiStateChange` time as is: it is the quantum start,
  up to 100 us late.
- ESP32-S3 example with `esp_light_sleep_start`: hangs in QEMU.
- Initial `power 0` line from simavr: broke the first stop of older tests.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test -p mspice-emu-bridge` | ok, 0 failed |
| `cargo test -p mspice-emu --test avr` | 27 passed, 0 failed |
| `cargo test -p mspice-emu --test esp32 power` / `blink_reports_waiti` | 4 passed, 0 failed |
| `cargo test -p mspice-emu --test stm32` (power tests) | passed |
| full workspace before merge | see the report of the merge commit |

## Test changes

- TC-028-1: `bridge/tests/protocol.rs` message count 14, scripted target
  offers `power`.
- TC-028-2: `serve` helpers of avr, stm32, esp32, esp32/classic tests
  expect `power` in the endpoint capabilities.

## Not verified, open points

- Renode tests hit the 10 s step timeout at host load 50+ (also with the
  old `MspiceEndpoint.cs`, measured); rerun when the host is quiet.
- Radio states (`domain` `radio`) after 024 to 027 have emulator support.
- ESP32-S3 light/deep sleep needs an RTC_CNTL sleep model in QEMU.
