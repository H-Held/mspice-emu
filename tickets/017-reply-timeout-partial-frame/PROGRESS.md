# 017 - Progress

- 2026-12-11: DRAFT.md 3.3 checked: `T_REPLY` "ends: the next message of the
  other side received"; a message is received when its frame is complete. So
  R1 applies: a reply completed after `T_REPLY` is `P0006`.
- 2026-12-11: new tests in `bridge/tests/sample.rs`:
  `value_started_in_time_but_completed_late_is_p0006` (first bytes at 90 ms,
  `timeout_ms` 200; before the fix: `no complete frame within 1000 ms` after
  1 s) and `value_split_but_completed_in_time_is_accepted` (R3).
- 2026-12-11: `bridge/src/session.rs` `Wire::receive`: with a partial frame
  the earlier of `T_FRAME` and `T_REPLY` applies; equal deadlines: `T_FRAME`
  text (frame rule first, as before).
- Bridge tests 85 passed (timing tests 5 runs in a row), clippy 1.100 clean.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-11 | ticket test in `sample.rs`, not `protocol.rs` | the reply that is due is `value`; `sample.rs` has the fake adapter that opens a sample |
