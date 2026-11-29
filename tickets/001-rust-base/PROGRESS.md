# 001 - Progress

Updated: 2026-11-29

## State

All requirements implemented. All checks in `eval.md` run locally on Windows.

## Next step

Write `SUMMARY.md`, archive, merge into `dev` locally. Push only after Henry's
release.

## Decisions and assumptions

- 2026-11-29: no lock, because the remote has no branches yet.
- 2026-11-29: time in integer picoseconds, because one 16 MHz AVR cycle is
  exactly 62500 ps. Internal only.
- 2026-11-29: an event exactly at the requested time is reported before
  "reached". Otherwise it could be lost.
- 2026-11-29: the adapter start function is part of the target list entry. A new
  target needs no change elsewhere.
- 2026-11-29: `unwrap`, `expect` and `panic` are denied by clippy outside tests.
  Helper functions in test files need a local `allow`.
- 2026-11-29: `args_os` and `writeln!`, because `args` and `println!` can panic.

## Ideas

- E0: check `cbor4ii` (MIT) for CBOR.

## Rejected approaches

- Nanoseconds: 16 MHz cycle is 62.5 ns, not exact.
- `ciborium`: available only under Apache-2.0.
- Network protocol now: SIL-00 defines it first.

## Tests

Tests were written first. RED: 22 of 23 failed. `starts_every_available_target`
passed on the empty target list. It now also checks the number of targets. Run
again with an empty list: failed as expected (left 0, right 1).

| Command | Result (summary line) |
|---|---|
| `cargo fmt --check` | exit 0 |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | exit 0 |
| `cargo test --workspace --release --locked` (3 runs) | 23 passed, 0 failed each time |
| `cargo test --workspace --release --locked -- --skip speed_medium --skip speed_slow` | 23 passed, 0 failed |
| `cargo deny --locked check` | `advisories ok, bans ok, licenses ok, sources ok` |
| C1, C2, C7 and wrong command with the real CLI | exact output, exit codes 0, 1 and 2 |
| C10: copy with `ciborium` 0.2.2, `cargo deny check licenses` | exit 4, `error[rejected]`, names `ciborium` |
| C12: copy with event time 11 instead of 10 | 1 failed on its assertion (left 10, right 11) |

Times: each test binary took at most 0.17 s in 3 runs. So every single test is
`fast`.

## Test changes

None. `starts_every_available_target` was tightened before its first commit.

## Open problems

- CI not tested. It runs only after the first push.
- Linux and macOS not tested locally.
