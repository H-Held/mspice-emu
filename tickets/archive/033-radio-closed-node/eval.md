# 033 - Radio: a closed node receives nothing more - Eval

## Setup

`cargo test --workspace --locked`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | close b, a sends 3 frames | no line and no delivery for b |
| C2 | R2 | negative | send from closed b | exact new error code and text |
| C3 | R1 | positive | frame that ends before b's close time | b still gets it |
| C9 | - | positive | existing tests `bridge/tests/radio.rs`, `radio_docs.rs` | all pass unchanged |

## Required tests

- all

## Done when

- All checks and required tests pass.
