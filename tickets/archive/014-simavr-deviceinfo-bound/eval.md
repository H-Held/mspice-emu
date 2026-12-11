# 014 - simavr bridge reads the ELF device name only inside its section - Eval

## Setup

`cargo test --workspace --locked`; AVR checks after `sh scripts/fetch-avr.sh`
and `sh scripts/build-examples-avr.sh` (Linux).

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1, R2 | negative | serve with an ELF whose deviceinfo string has no NUL (built in the test) | `EMU011`, exit as for bad firmware, no crash (also under valgrind) |
| C2 | R3 | positive | AVR tests | 15 pass |

## Required tests

- all

## Done when

- All checks and required tests pass.
