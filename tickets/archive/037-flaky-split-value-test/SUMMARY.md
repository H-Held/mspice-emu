# 037 - Summary

- Result: done. Cause: test timing, not the session code. The test gave the
  runner 110 ms of slack (`T_REPLY` 200 ms, second part sent 90 ms after the
  sample). Fix: the positive test uses `T_REPLY` 800 ms (TC-037-1); same parts,
  same pauses, same expected messages. Session code unchanged.
- Merged into: `dev` (by the main session)
- Version impact: none (CHANGELOG entry marked `(Z)`, the format needs one)
- Last complete progress: this branch, `tickets/037-flaky-split-value-test/SUMMARY.md`

## Cause and evidence (R1)

- CI log of the failure (dev run 48790314648, attempt 1, macos-15): `sample`
  binary starts 13:16:55.120, test `FAILED` at 13:16:55.338, so 218 ms after
  the start. A pass takes about 95 ms. 218 ms = `T_REPLY` (200 ms) plus
  set-up: the endpoint sent `P0006`, the client got it instead of `uart`.
- `T_REPLY` starts when the session sends `sample` (`session.rs`,
  `sample_sent`). The test then sleeps 30 ms and 60 ms. A runner that is
  not scheduled for more than about 110 ms in that window misses the 200 ms.
- Proof with fault injection: 200 runs, each test process stopped
  (SIGSTOP/SIGCONT) for 150 ms at a random time 0 to 80 ms after start, test
  with a probe that prints the client times and the received message:
  44 pass, 156 fail. Every failure got `bye` `P0006 timeout: no value within
  200 ms`, the same assertion as on CI (`sample.rs:399` before the change),
  and had sent the second part >= 199.96 ms after it received the sample;
  every pass had sent it <= 199.63 ms after. The split is exactly at
  `T_REPLY`: no failure with timely data.
- No race in the session code: the reader thread forwards every chunk
  without gating (`spawn_reader`), and `recv_timeout` takes a queued chunk
  before it reports a timeout. 200 runs under load (24 runs in parallel plus
  24 busy loops on 12 CPUs) without injection: 200 pass, longest second-part
  time 103 ms (Linux keeps sleeps accurate; macOS runners do not).

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-11 | Change the test, not `session.rs` | evidence above: failures only when the data really came after `T_REPLY` |
| 2026-12-11 | `T_REPLY` 800 ms (not larger, not shorter pauses) | 710 ms slack instead of 110 ms; stays below `T_FRAME` (1000 ms), so while the frame is partial the `T_REPLY` deadline is still the earlier one and the code path of emu#017 is the same; pauses 30/60 ms kept so the frame is still really split |
| 2026-12-11 | `session_at_sample(timeout_ms)` parameter; the 017 negative test passes 200 | its limits (200 ms, waited 150 to 800 ms) stay unchanged (R2, eval C3) |

## Tests

| Command | Result (summary line) |
|---|---|
| fault injection 150 ms stop, 200 runs, old test | 44 pass, 156 fail (all `P0006`) |
| fault injection 150 ms stop, 200 runs, new test | 200 pass, 0 fail |
| load: 24 parallel + 24 busy loops, 200 runs, new test | 200 pass, 0 fail (C2) |
| load as above, 200 runs, `value_started_in_time_but_completed_late_is_p0006` (unchanged) | 200 pass, 0 fail (C3) |
| temp copy of `session.rs` that drops a partial frame on the next chunk | new test FAILED (still detects a broken split frame) |
| `cargo test --workspace --locked --no-fail-fast` | all ok except `avr.rs`, `esp32.rs`, `rtl.rs`, `stm32.rs`: `EMU008` only (emulators not fetched in this worktree; CI runs them); `sample.rs` 7 passed |
| Docker `rust:1.100` clippy `-D warnings` | exit 0 |

## Test changes

- TC-037-1: `docs/TEST_CHANGES.md`, BOARD "Test changes", test comment,
  commit trailer.

## Not verified, open points

- C4 (CI green on Linux, macOS, Windows): after the main session pushes.
