# 031 - AVR UART: reserved parity mode gives the same format and frame length - Eval

## Setup

`cargo test --workspace --locked`; AVR checks after `sh scripts/fetch-avr.sh`
and `sh scripts/build-examples-avr.sh` (Linux).

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | firmware with `UPM0 = 01`, 8 data bits, 1 stop bit, sends two bytes back to back | format `8N1`, start times 10 bit times apart |
| C2 | R1 | negative | same firmware before the fix | start times 11 bit times apart (test fails) |
| C3 | R2 | positive | firmware with `UPM0 = 10` (even), two bytes | format `8E1`, 11 bit times apart, as before |
| C4 | - | positive | existing AVR tests | all pass unchanged |

## Required tests

- all

## Done when

- All checks and required tests pass.
