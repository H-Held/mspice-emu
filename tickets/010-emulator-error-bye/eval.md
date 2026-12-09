# 010 - Emulator errors as `bye` - Eval

## Setup

`sh scripts/fetch-avr.sh && sh scripts/build-examples-avr.sh`,
`sh scripts/fetch-stm32.sh && sh scripts/build-examples-stm32.sh`,
`sh scripts/fetch-verilator.sh` (Linux or WSL).
Test client of emu#004.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | example `adc`, pin map without the ADC node | client receives `bye` with the MSpice#043 code and text starting `EMU012: ADC channel`; connection closed |
| C2 | R1 | negative | valid pin map, same firmware | no `bye` with that code; normal run |
| C3 | R2 | positive | C1 | stderr `error EMU012: ...` and exit 1 as before |
| C4 | R3 | negative | bad firmware file | `EMU011` before `hello` as before; no `bye` |
| C5 | edge | negative | client closes socket before the error | no hang (test timeout 10 s); stderr and exit as before |
| C6 | R1 | positive | STM32 example with ADC, pin map without the ADC node | `bye` with the MSpice#043 code and text starting `EMU012: ADC channel`; connection closed |
| C7 | R1 | positive | RTL design that calls `$finish` | `bye` with the MSpice#043 code and text starting `EMU026: design called $finish`; connection closed |

## Required tests

- all, including `speed_medium`.

## Done when

- All checks pass on Linux and in WSL; Windows and macOS CI green.
