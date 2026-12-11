# 030 - simavr bridge keeps every pending input beyond the simavr timer pool - Eval

## Setup

`cargo test --workspace --locked`; AVR checks after `sh scripts/fetch-avr.sh`
and `sh scripts/build-examples-avr.sh` (Linux).

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1, R4 | positive | `uart_echo.hex`: one `uart` input of 200 bytes after the receiver is on, run to the end | 200 echoed bytes, same order and values; stderr without `pool is full` |
| C2 | R1 | positive | 100 pending pin levels on an `in` pin, then run | every level change reaches the firmware at its cycle (echo pin or event list) |
| C3 | R2 | negative | 4097 pending UART bytes | `error EMU015 too many pending UART bytes`, exit as before |
| C4 | R2 | negative | 4097 pending pin levels | `error EMU015 too many pending input levels` |
| C5 | R3 | negative | 100 pending bytes, `discard` in the middle | bytes after the discard cycle never arrive, the others do |
| C6 | - | positive | existing AVR tests | all pass unchanged |

## Required tests

- all

## Done when

- All checks and required tests pass.
