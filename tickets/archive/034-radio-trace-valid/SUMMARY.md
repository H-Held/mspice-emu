# 034 - Summary

- Result: done. Position limit +-1000000 m (`EMU064`); trace lines kept
  over `EMU068`; frames without receiver documented.
- Branch: stacked on `ticket/033-radio-closed-node` (032 and 033 change
  the same lines in `medium.rs`, `docs/radio.md`); merge after 033.
- Merged into: `dev` (by the main session)
- Version impact: Z
- Last complete progress: this `SUMMARY.md` (done in one session)

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-11 | R1 by a position limit: every coordinate of nodes, wall ends and interferers within +-1000000 m (`POSITION_LIMIT_M`, exported) | 1000 km is far beyond any 2.4 GHz link; largest distance 3.5e6 m gives about 171 dB path loss, finite. A limit keeps RSSI physical; a clamped "lowest RSSI" would hide a config error |
| 2026-12-11 | Text `position <v> m out of range -1000000..1000000 m`; values from 1e15 in exponent form (`1e200`) | readable; plain `f64` display would print 201 digits |
| 2026-12-11 | Config text: the limit error names the line of the key; `Medium::new`/`validate` keep `radio config: ...` without line | ticket edge case; the API has no lines |
| 2026-12-11 | Non-finite positions keep the old text `position <v> is not a finite number` | existing behaviour, checked first |
| 2026-12-11 | R2: lines are not lost. Own write loop with `Write::write`: lines taken whole are dropped from the backlog, the rest stays; the same writer continues at the cut byte, a new writer (`set_trace`) gets the cut line whole | "written again" is better than "lost"; byte offset avoids doubled or cut lines in the writer that finally takes them |
| 2026-12-11 | A failing `flush` after a complete write: lines count as written | the writer took the bytes; resending could double them |
| 2026-12-11 | R3: frame without receiver gives no line, documented only | ticket: no trace format change without Henry |

## Rejected approaches

- Writing `rssi` as `null` or a lowest number: trace format change (needs
  Henry) or a fake value.
- Keeping `write_all`: it hides how many bytes the writer took.

## Tests

New in `bridge/tests/radio.rs` (section emu#034). Before the fix
`positions_beyond_the_limit_are_emu064` (config accepted, trace `-inf`),
`trace_lines_after_a_write_error_go_to_the_same_writer_later` and
`trace_lines_after_a_write_error_go_whole_to_a_new_writer` (lines lost)
failed. `positions_at_the_limit_give_a_number_as_rssi` (C2) and
`frame_without_any_receiver_gives_no_trace_line` (C4, with a tuned control)
pass before and after.

| Command | Result (summary line) |
|---|---|
| `cargo test --workspace --release --locked -- --skip speed_medium --skip speed_slow` | all ok, 228 passed, 0 failed; radio 49, radio_docs 9 |
| `cargo fmt --all --check` | ok |
| clippy 1.100 Docker (`-D warnings`) | CLIPPY 0 |
| medium and slow classes | not run locally; CI runs them |

## Test changes

None. Existing radio tests unchanged and passing.

## Open points

None.
