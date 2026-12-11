# 035 - Radio config reader: BOM, strict TOML numbers, inline `radio` table, line numbers - Eval

## Setup

`cargo test --workspace --locked`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | BOM + `[radio]` + `loss_rate = 5` | `EMU064` range error (table read) |
| C2 | R2 | negative | each invalid number form | `EMU064` with exact text and line |
| C3 | R3 | negative | `radio = { seed = 1 }` | `EMU064` exact text |
| C4 | R4 | negative | `period_us = 99999999999999` | text with line number |
| C5 | R2 | positive | valid numbers (`1e3`, `1_000`, `-0.5`) | read as before |
| C9 | - | positive | existing tests `bridge/tests/radio.rs`, `radio_docs.rs` | all pass unchanged |

## Required tests

- all

## Done when

- All checks and required tests pass.
