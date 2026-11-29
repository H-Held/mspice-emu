# 001 - Rust base - Eval

## Setup

Rust 1.100.0, `cargo-deny` 0.22.2. Commands from the repository root. Build:
`cargo build --release --locked`. CLI: `target/release/mspice-emu`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `mspice-emu list-targets` | exit 0; `scripted` is `available`, the other 4 are `planned` |
| C2 | R1 | negative | `mspice-emu demo --target nope`; `mspice-emu demo --target esp32s3` | exit 1 each; stderr exactly `error EMU001: unknown target 'nope'` and `error EMU002: target 'esp32s3' is planned and cannot be started yet`; stdout empty |
| C3 | R2 | positive | `cargo test -p mspice-emu-bridge --release --locked --test scripted advance` | tests for order, exact target time, first event, event at the target time and same-time events pass |
| C4 | R2 | negative | `cargo test -p mspice-emu-bridge --release --locked --test scripted rejects` | unknown pin and time backwards: exact code and text, state unchanged |
| C5 | R3 | positive | `cargo test -p mspice-emu-bridge --release --locked --test script accepts` | pass |
| C6 | R3 | negative | `cargo test -p mspice-emu-bridge --release --locked --test script rejects` | every invalid script gives exact code, line and text |
| C7 | R4 | positive | `mspice-emu demo` | exit 0; pin events in time order, then the end time |
| C8 | R4 | negative | `cargo test -p mspice-emu --release --locked` | wrong arguments: exit 2, exact `EMU006` text, stdout empty; failing output: `EMU007` |
| C9 | R5 | positive | `cargo deny check`; `cargo tree --locked` | exit 0; only the two own crates |
| C10 | R5 | negative | temporary copy: `cargo add ciborium -p mspice-emu-bridge`, then `cargo deny check licenses` | exit not 0; `ciborium` rejected because of Apache-2.0 |
| C11 | R6 | positive | `cargo fmt --check`; `cargo clippy --workspace --all-targets --locked -- -D warnings`; `cargo test --workspace --release --locked` | all exit 0 |
| C12 | R6 | negative | temporary copy: change one expected event time in a test, run the tests | the test fails on its assertion |

CI on GitHub runs only after the first push. Until then: not tested.

## Required tests

- all

## Done when

- All checks and required tests pass. E0 is still open.
