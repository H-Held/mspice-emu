# 036 - Radio: a microwave carrier on the band edge counts like a frame on the edge - Eval

## Setup

`cargo test --workspace --locked`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | repro above | `ok` |
| C2 | R1 | positive | sweep `[2480, 2490]` | `interference` as now |
| C9 | - | positive | existing tests `bridge/tests/radio.rs`, `radio_docs.rs` | all pass unchanged |

## Required tests

- all

## Done when

- All checks and required tests pass.
