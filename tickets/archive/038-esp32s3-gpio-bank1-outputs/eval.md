# 038 - ESP32-S3: GPIO32 to GPIO48 as plain outputs are reported - Eval

## Setup

`sh scripts/fetch-esp32.sh` (or the repo's ESP32-S3 setup), build of the
patched QEMU, `cargo test --workspace --locked`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | test firmware toggles GPIO40 every 10 ms | `edge` on `GPIO40` every 10 ms +- 1 us |
| C2 | R1 | positive | same with GPIO36 and GPIO48 | `edge` messages |
| C3 | R3 | negative | firmware writes bit of GPIO22 | no `edge` |
| C4 | R2 | positive | firmware reads `GPIO_OUT1_REG` after W1TS/W1TC, prints it on UART0 | expected value |
| C5 | R4 | positive | EN low while GPIO40 high | `edge GPIO40 0` at EN low |
| C6 | - | negative | all existing ESP32-S3 tests | unchanged and green |

## Required tests

- all

## Done when

- All checks and required tests pass.
