# 036 - Summary

- Result: done. `microwave_hit` uses the open band like `band_fraction`:
  a carrier touching the band edge does not count.
- Branch: stacked on `ticket/035-radio-config-reader` (the docs line is
  next to lines changed by 032 in `docs/radio.md`); merge after 035.
- Merged into: `dev` (by the main session)
- Version impact: Z
- Last complete progress: this `SUMMARY.md` (done in one session)

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-11 | Carrier counts iff its frequency range during the frame meets the open band: `c_lo < band_hi && c_hi > band_lo` | R1, same rule as frames and routers (`hi <= lo` gives 0); a fixed carrier (sweep low = high) strictly inside still counts, which `f_lo < f_hi` would have broken |
| 2026-12-11 | Frequency used for path loss unchanged (lowest carrier frequency in the band, or the lower edge) | out of scope; no result change for carriers inside |

## Tests

New in `bridge/tests/radio.rs` (section emu#036):
`microwave_touching_the_band_edge_does_not_count` (C1, failed before the
fix: `interference` instead of `ok`),
`microwave_inside_the_band_for_any_time_counts` (C2 with `[2480, 2490]`,
fixed carriers inside), `frames_touching_the_band_edge_do_not_count`
(Wi-Fi 1 and 5 touch at 2422 MHz, same rule).

| Command | Result (summary line) |
|---|---|
| `cargo test --workspace --release --locked -- --skip speed_medium --skip speed_slow` | all ok, 238 passed, 0 failed; radio 59, radio_docs 9 |
| `cargo fmt --all --check` | ok |
| clippy 1.100 Docker (`-D warnings`) | CLIPPY 0 |
| medium and slow classes | not run locally; CI runs them |

## Test changes

None. Existing radio tests unchanged and passing.

## Open points

None.
