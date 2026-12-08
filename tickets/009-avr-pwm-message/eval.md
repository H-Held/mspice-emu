# 009 - AVR `pwm` message - Eval

## Setup

`sh scripts/fetch-avr.sh && sh scripts/build-examples-avr.sh` (Linux or WSL).
Test client of emu#004 (`bridge/tests/client/`).

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `hello` of `atmega328p` | capability `pwm` listed; PD6 (`OC0A`) offers it |
| C2 | R2, R3 | positive | example `pwm`, client agrees `pwm`, horizon 10 s | exactly one `pwm` on PD6: `period_ps` 1024000000, `high_ps` 260000000, `polarity` `high`; no `edge` on PD6 after it |
| C3 | R2 | negative | same, client does not agree `pwm` | no `pwm` message; edges as in emu#005 |
| C4 | R6 | positive | edges rebuilt from C2 vs edge list of C3 | identical to the ps |
| C5 | R6 | negative | temporary copy: `high_ps` off by 1 tick | C4 test fails |
| C6 | R4 | positive | C3 with horizon 100 s (about 195312 edges) | stderr has `notice EMU020: pin PD6 sends PWM edge by edge (976.5625 Hz, about 195312 edges in this horizon); ...` once |
| C7 | R4 | negative | C3 with horizon 10 s (about 19531 edges) | no `EMU020` line |
| C8 | R4 | negative | C6 with `--pwm-notice-edges 0` | no `EMU020` line |
| C9 | R5 | positive | C2 twice | identical message lists |
| C10 | edge | positive | test firmware: fast PWM as example `pwm`, `OCR0A` = 0, later 255 | first `pwm` `high_ps` 4000000 (OCR + 1 = 1 tick); second `high_ps` = `period_ps` 1024000000 (constant high) |

## Required tests

- all, including `speed_medium`.

## Done when

- All checks pass on Linux and in WSL.
