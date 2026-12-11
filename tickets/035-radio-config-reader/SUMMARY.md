# 035 - Summary

- Result: done. `[radio]` reader: BOM skipped, TOML number grammar, i64
  overflow text, root `radio` key rejected, every value error with line,
  docs on `None`.
- Branch: stacked on `ticket/034-radio-trace-valid` (034 changed the same
  position code in `config.rs`); merge after 034.
- Merged into: `dev` (by the main session)
- Version impact: Z
- Last complete progress: this `SUMMARY.md` (done in one session)

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-11 | Range checks stay in one place (`validate`, now `check(lines)`); `parse` passes the line of every key read; API configs keep `radio config: <reason>` | R4 without a second copy of every limit (F32); `Medium::new` has no text |
| 2026-12-11 | Own TOML number grammar (`toml_number`): decimal integers and floats only; `inf`, `nan`, hex, octal, binary stay unsupported (`is not a number`) | R2; unsupported forms were already rejected, documented now |
| 2026-12-11 | Text for i64 overflow: `integer <text> out of range -9223372036854775808..9223372036854775807`, for float keys too | TOML: integers must fit i64; `<text>` as written |
| 2026-12-11 | `period_us` overflow: `period_us <n> out of range 1..18446744073709` | old text had no range; largest value whose ps fit u64 |
| 2026-12-11 | Root `radio = ...` / `radio.x = ...`: `'radio' as a key is not supported; use [radio] tables`; only at root, `radio` keys in other tables stay skipped | R3; `[other] radio = "not ours"` in the existing full-config test must stay valid |
| 2026-12-11 | BOM only at the start; a BOM elsewhere is part of the line (`invalid key`) | R1; TOML allows a BOM only there |
| 2026-12-11 | Position limit of 034 now checked in `check` with the line (no extra reader method) | same texts and lines as 034 |
| 2026-12-11 | `RadioError::value` removed (crate private, no user left) | dead after R4 |

## Rejected approaches

- Range checks while reading each key in `build`: duplicates every limit of
  `validate`.

## Tests

New in `bridge/tests/radio.rs` (section emu#035). Before the fix 5 failed:
`leading_bom_is_skipped` (C1), `numbers_that_are_not_toml_are_emu064` (C2),
`integers_out_of_range_say_so`, `radio_key_at_root_is_emu064` (C3),
`value_errors_name_their_line` (C4). `toml_numbers_are_read_as_before`
(C5) and `any_radio_table_gives_some` (R5) pass before and after.

| Command | Result (summary line) |
|---|---|
| `cargo test --workspace --release --locked -- --skip speed_medium --skip speed_slow` | all ok, 235 passed, 0 failed; radio 56, radio_docs 9 |
| `cargo fmt --all --check` | ok |
| clippy 1.100 Docker (`-D warnings`) | CLIPPY 0 |
| medium and slow classes | not run locally; CI runs them |

## Test changes

- TC-035-1: `config_errors_name_line_and_reason`: 9 value-error
  expectations get their line (`radio config line <n>: ...`), reasons
  unchanged. Reason: R4. Proof: line lookup off by one fails the test.
  Own commit `b31a89a`; the fix commit `c5de74c` alone fails these 9 old
  expectations by design. Recorded in `docs/TEST_CHANGES.md`, BOARD, test
  comment, commit trailer.

## Open points

None.
