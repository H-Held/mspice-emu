# 001 - Summary

- Result: Rust workspace with target list, `Adapter` interface, scripted test
  microcontroller, `mspice-emu list-targets` and `demo`. E0 is still open.
- Merged into: dev (locally; push after Henry's release)
- Version impact: Y
- Last complete progress: commit `f64d6320c937fdeb9c512714b4d7fbc49d7fbd21`, `tickets/001-rust-base/PROGRESS.md`
- Lock: none. The remote had no branches yet.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-11-29 | Time in integer picoseconds, internal only | One 16 MHz AVR cycle is exactly 62500 ps |
| 2026-11-29 | Event at the requested time comes before "reached" | It cannot be lost |
| 2026-11-29 | Start function is part of the target list entry | A new target needs no change elsewhere |
| 2026-11-29 | Clippy denies `unwrap`, `expect`, `panic` outside tests | No panic on user input |
| 2026-11-29 | Crate version `0.0.0` | Henry decides the first release |

## Rejected approaches

- Nanoseconds: 62.5 ns per AVR cycle is not exact.
- `ciborium`: available only under Apache-2.0. Candidate for E0: `cbor4ii` (MIT).
- Network protocol now: SIL-00 defines it first.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo fmt --check` | exit 0 |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | exit 0 |
| `cargo test --workspace --release --locked` (3 runs) | 23 passed, 0 failed each time, all `fast` |
| `cargo test --workspace --release --locked -- --skip speed_medium --skip speed_slow` | 23 passed, 0 failed |
| `cargo deny --locked check` | `advisories ok, bans ok, licenses ok, sources ok` |
| Copy with `ciborium`: `cargo deny check licenses` | exit 4, `ciborium` rejected |
| Copy with a wrong event time | 1 failed on its assertion |

## Test changes

None.

## Not verified, open points

- CI: runs only after the first push.
- Linux and macOS: not tested locally.
