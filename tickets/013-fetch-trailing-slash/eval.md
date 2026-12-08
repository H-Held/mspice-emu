# 013 - fetch.sh rejects a destination that ends in a slash - Eval

## Setup

`cargo test --workspace --locked`; AVR checks after `sh scripts/fetch-avr.sh`
and `sh scripts/build-examples-avr.sh` (Linux).

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | `sh scripts/fetch.sh file://<src> <sha> downloads/a/`, with and without `downloads/a` | exit 1, `FETCH003`, no `.part` file |
| C2 | R2 | positive | existing `fetch.rs` tests | pass unchanged |

## Required tests

- all

## Done when

- All checks and required tests pass.
