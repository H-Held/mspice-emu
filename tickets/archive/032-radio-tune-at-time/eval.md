# 032 - Radio: `tune` takes effect at the node's time, not at settle time - Eval

## Setup

`cargo test --workspace --locked`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1, R2 | positive | repro above in both call orders | same result in both orders: b gets the frame |
| C2 | R1 | negative | b tuned to ch6 before the frame starts | b does not get the frame, in both orders |
| C3 | R3 | positive | docs | text matches the behaviour of a test with two frames at the same time |
| C9 | - | positive | existing tests `bridge/tests/radio.rs`, `radio_docs.rs` | all pass unchanged |

## Required tests

- all

## Done when

- All checks and required tests pass.
