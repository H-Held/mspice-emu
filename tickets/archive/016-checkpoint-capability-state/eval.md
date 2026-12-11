# 016 - Checkpoint and restore when the capability is offered - Eval

## Setup

`cargo test --workspace --locked`; AVR checks after `sh scripts/fetch-avr.sh`
and `sh scripts/build-examples-avr.sh` (Linux).

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | `Endpoint::new` with `checkpoint`, engine hello with `checkpoint`, `checkpoint` in `idle` | the chosen behaviour of R1, no `P0008` for an agreed message |
| C2 | R2 | positive | protocol tests | pass |

## Required tests

- all

## Done when

- All checks and required tests pass.
