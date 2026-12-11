# 015 - Endpoint keeps a sample that follows an output event - Eval

## Setup

`cargo test --workspace --locked`; AVR checks after `sh scripts/fetch-avr.sh`
and `sh scripts/build-examples-avr.sh` (Linux).

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1, R2 | negative | fake adapter: edge at 100 ps, then `Sample` at 100 ps; engine `advance` | engine gets `edge`, then `sample`; after `value`, the run goes on; before the fix the test fails |
| C2 | R3 | positive | all protocol and AVR tests | pass |

## Required tests

- all

## Done when

- All checks and required tests pass.
