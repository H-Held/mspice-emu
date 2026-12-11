# 035 - Radio config reader: BOM, strict TOML numbers, inline `radio` table, line numbers

- Status: in-progress
- Difficulty: medium (parser details, error texts)
- Task: none
- Requested by: Henry (standing order, WORKFLOW.md "Cleanup ticket": bug found by 029)
- Locked by: DennisPockrandt
- Base: dev
- Branch: ticket/035-radio-config-reader
- Merge into: dev
- Needs: none
- Related: 029 (findings F14, F15, F16, F17, F18), 024
- Decision: none
- Version impact: Z

## Goal

The `[radio]` reader (`bridge/src/radio/config.rs`) silently ignores or
wrongly accepts input: a UTF-8 BOM before `[radio]` skips the whole table
(`Ok(None)`, no range checks); numbers that are not TOML are accepted
(`1e_0`, `-_0`, `.5`, `1.`, `01`); an integer above i64 gives "is not a
number"; `radio = { seed = 1 }` is silently ignored; `seed`, `period_us`,
`mains_hz` errors have no line number. `docs/radio.md` says "No `[radio]`
table: `Ok(None)`", but `[[radio.node]]` alone gives `Some`.

## Requirements

- R1: A leading BOM is skipped.
- R2: Numbers follow TOML: the forms above give `EMU064` with the line;
  integers out of range say so.
- R3: An inline or dotted `radio` key at root gives `EMU064` (not supported),
  not silence.
- R4: Every value error names its line.
- R5: `docs/radio.md` describes when `parse` returns `None`.

## Edge cases and errors

- Valid configs: same result as now.

## Affected areas

- `bridge/src/radio/config.rs`, `bridge/src/radio/mod.rs`, `docs/radio.md`, `bridge/tests/radio.rs`.

## Out of scope

- Other parts of the radio model; protocol messages; trace fields.

## Decisions and assumptions

- 2026-12-11: found by cleanup 029 (review of emu#024), reproduced with a
  scratch program against `mspice_emu_bridge::radio` on `dev` (`41458e9`).
