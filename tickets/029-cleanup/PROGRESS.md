# 029 - Progress

Updated: 2026-12-11 UTC

## State

- Base: `dev` `41458e9`.
- Review done: 36 findings, list in `docs/reviews/2026-12-11-029-cleanup.md`.
- Fixed F1 to F5 (`7e95183`, `f0192ae`, `af1e341`). Bug tickets 030 to 036.

## Next step

- Full test run, SUMMARY, merge.

## Decisions and assumptions

- 2026-12-11: `bridge/` counts as locked (023 lists `bridge/`): no change
  there, findings only.
- 2026-12-11: review report as new file in `docs/reviews/` and CHANGELOG
  entry although `docs/` and `CHANGELOG.md` are in 018/021/023 areas:
  ordered by Henry (2026-12-11) and by the merge rules; new file, no overlap
  with their changes.
- 2026-12-11: benchmark = release build, median of 3 runs (TESTING.md);
  no other Rust benchmark rule found.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release --locked -p mspice-emu --test avr` (local simavr build) | 16 passed |
| `cargo test --release --locked -p mspice-emu-hygiene --test fetch` | 3 passed |

## Test changes

None.

## Open problems

None.
