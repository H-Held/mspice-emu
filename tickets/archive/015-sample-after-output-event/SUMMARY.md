# 015 - Summary

- Result: done. `endpoint.rs`: `rest_at` opens a sample at the event time; `event_time` resumes there after the value; tests `bridge/tests/sample_after_event.rs`.
- Merged into: `dev`
- Version impact: Z
- Last complete progress: commit `c13faa0`, `tickets/015-sample-after-output-event/PROGRESS.md`

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-11 | events before the sample in one reply, `stopped` after the value | R2 order by time |
| 2026-12-11 | reason `event` after a resumed run, also with no event after the value | events of that time were already sent |

## Rejected approaches

- None.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release --locked -p mspice-emu-bridge` | 87 passed (3 of 4 new tests failed before the fix) |
| CI `ticket/015-sample-after-output-event` | green: Linux, macOS, Windows, emulators, deny |

## Test changes

None (new tests only).

## Open points

None.
