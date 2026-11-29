# Testing

Rules and time classes: [WORKFLOW.md](WORKFLOW.md#tests). Run commands from the
repository root. They apply as soon as the branch contains the Cargo workspace
(`Cargo.toml`).

```sh
cargo fmt --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --release --locked
cargo deny check
```

Fast: `cargo test --workspace --release --locked -- --skip speed_medium --skip speed_slow`

No workspace on the branch: no code tests exist. Run the checks in `eval.md`.

## Set a time class

- Put the test into a module `speed_medium` or `speed_slow`. Fast tests: normal.
- Measure first: release build, median of 3 runs. Note the times in
  `PROGRESS.md`. A wrong class is test manipulation.
