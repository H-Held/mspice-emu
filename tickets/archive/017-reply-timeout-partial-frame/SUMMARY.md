# 017 - Summary

- Result: done. `bridge/src/session.rs`: partial frame keeps the reply deadline; tests in `bridge/tests/sample.rs`.
- Merged into: `dev`
- Version impact: Z
- Last complete progress: commit `4ba31a1`, `tickets/017-reply-timeout-partial-frame/PROGRESS.md`

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-11 | R1 applies: DRAFT 3.3 `T_REPLY` ends when the message is received | a message is received when its frame is complete |
| 2026-12-11 | earlier deadline of `T_FRAME` and `T_REPLY`; equal: `T_FRAME` | R3: other timeouts unchanged |

## Rejected approaches

- None.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release --locked -p mspice-emu-bridge` | 85 passed (new test failed before the fix: T_FRAME text after 1 s) |
| CI `ticket/017-reply-timeout-partial-frame` | green: Linux, macOS, Windows, emulators, deny |

## Test changes

None (new tests only).

## Open points

None.
