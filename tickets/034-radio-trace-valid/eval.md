# 034 - Radio trace: always valid JSON, lines not lost, frames without receiver documented - Eval

## Setup

`cargo test --workspace --locked`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | nodes at +-1e200 m (API and config text) | error `EMU064` with exact text, or a valid JSON line |
| C2 | R1 | positive | normal distances | lines unchanged |
| C3 | R2 | negative | failing writer, then good writer | behaviour as documented |
| C4 | R3 | positive | one node sends | docs and behaviour match |
| C9 | - | positive | existing tests `bridge/tests/radio.rs`, `radio_docs.rs` | all pass unchanged |

## Required tests

- all

## Done when

- All checks and required tests pass.
