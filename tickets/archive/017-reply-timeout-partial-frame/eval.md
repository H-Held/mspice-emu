# 017 - Reply timeout also runs while a frame is partial - Eval

## Setup

`cargo test --workspace --locked`; AVR checks after `sh scripts/fetch-avr.sh`
and `sh scripts/build-examples-avr.sh` (Linux).

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 or R2 | negative | `timeout_ms=100`, first byte of `value` at 90 ms, rest at 900 ms | `P0006` (R1) or accepted with the documented rule (R2) |
| C2 | R3 | positive | protocol tests | pass |

## Required tests

- all

## Done when

- All checks and required tests pass.
