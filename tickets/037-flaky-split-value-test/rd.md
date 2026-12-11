# 037 - Test value_split_but_completed_in_time_is_accepted fails on slow runners

- Status: in-progress
- Difficulty: easy (test timing, no product change expected)
- Task: none
- Requested by: Henry (standing order: bug found while merging 029)
- Locked by: DennisPockrandt
- Base: dev
- Branch: ticket/037-flaky-split-value-test
- Merge into: dev
- Needs: none
- Related: 017
- Decision: none
- Version impact: none

## Goal

`bridge/tests/sample.rs` `value_split_but_completed_in_time_is_accepted`
(from 017) failed once on `macos-15` (dev run 48790314648, commit `41458e9`
that changed only ticket files) and passed on rerun:

```
panicked at bridge/tests/sample.rs:399:5:
assertion failed: matches!(client.recv(STEP), Got::Message(Message::Uart(_)))
```

The test sleeps 30 ms and 60 ms between the two parts of a frame and expects
the frame to arrive within `T_REPLY` (200 ms). On a loaded runner the time
between `session_at_sample()` and the second part can exceed the limit, or
`STEP` is too short for the receive.

## Requirements

- R1: Find the cause (test timing or a real race in the session code) and
  write it in `SUMMARY.md` with evidence (e.g. a loop of 200 runs under load).
- R2: If it is the test: make it robust without weakening what it checks
  (the split frame within `T_REPLY` is one message). This is a test change
  (`Test-Change:` trailer, `docs/TEST_CHANGES.md`).
- R3: If it is the session code: fix it with a positive and a negative test.
- R4: 200 repeated runs on Linux with `stress`-like load pass; CI green on
  all three systems.

## Edge cases and errors

- The 017 negative test (partial frame times out at `T_REPLY`) keeps its
  limits unchanged.

## Affected areas

- `bridge/tests/sample.rs`, possibly `bridge/src/session.rs`
