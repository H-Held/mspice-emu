# 033 - Summary

- Result: done. A closed node hears no frame that starts after its close
  time; its queue no longer grows; calls of a closed node give `EMU066`.
- Branch: stacked on `ticket/032-radio-tune-at-time` (same lines in
  `medium.rs`, `docs/radio.md`); merge after 032.
- Merged into: `dev` (by the main session)
- Version impact: Z
- Last complete progress: this `SUMMARY.md` (done in one session)

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-11 | Close time = horizon before `close`; frames that start after it: not heard (no line, no delivery); start at or before it: heard | R1 says "start after"; the existing test `lagging_node_holds_back_every_result` needs a frame that starts exactly at the close time to be heard |
| 2026-12-11 | Results final only after `close` returned: trace line kept, delivery dropped | R1 "queue does not grow"; the frame was on the air while the node listened; nobody can take the delivery any more |
| 2026-12-11 | Error code `EMU066`, text `radio node '<id>' is closed` | EMU060 to EMU069 all used; 070 to 089 reserved by 025, 027. A closed node's horizon is the largest time, so it fits the time error `EMU066`; own stable text |
| 2026-12-11 | Second `close`: `Ok([])`, no error | ticket assumption; makes cleanup code idempotent |
| 2026-12-11 | `set_receive` on a closed node stays allowed | not in R2; harmless (no more deliveries) |

## Rejected approaches

- Closed node hears only frames that end before the close time (like the
  032 tune rule): breaks the unchanged existing test above and R1 wording.

## Tests

New in `bridge/tests/radio.rs` (section emu#033). Before the fix on 032
`closed_node_gets_no_frames_that_start_after_its_close`,
`frame_final_after_the_close_is_traced_but_not_queued` and
`calls_of_a_closed_node_are_emu066` failed (3 `ok` lines to b; delivery
kept; old `EMU066` horizon text); `close_returns_a_frame_that_ended_before_the_close`
(C3, positive) passed before and after.

| Command | Result (summary line) |
|---|---|
| `cargo test --workspace --release --locked -- --skip speed_medium --skip speed_slow` | all ok, 223 passed, 0 failed; radio 44, radio_docs 9 |
| `cargo fmt --all --check` | ok |
| clippy 1.100 Docker (`-D warnings`) | CLIPPY 0 |
| medium and slow classes | not run locally; CI runs them |

## Test changes

- TC-033-1: `bridge/tests/radio_docs.rs` `sample_trace`: `esp2` advances to
  2 ms before `close`; expected 3 lines unchanged. Reason: R1 (esp2 closed
  at 0 ps no longer hears the BLE frame at 1 ms). Proof: field `len`
  renamed in a temp copy, `trace_matches_the_schema` fails. Recorded in
  `docs/TEST_CHANGES.md`, BOARD, test comment, commit trailer.

## Open points

None.
