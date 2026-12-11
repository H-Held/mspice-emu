# 034 - Radio trace: always valid JSON, lines not lost, frames without receiver documented

- Status: in-progress
- Difficulty: medium (number limits, error path of the trace)
- Task: none
- Requested by: Henry (standing order, WORKFLOW.md "Cleanup ticket": bug found by 029)
- Locked by: DennisPockrandt
- Base: dev
- Branch: ticket/034-radio-trace-valid
- Merge into: dev
- Needs: none
- Related: 029 (findings F11, F12, F13), 024
- Decision: none
- Version impact: Z

## Goal

Three trace problems in `bridge/src/radio/`: (1) positions are only checked
to be finite; far apart nodes (`[1e200,0,0]`, `[-1e200,0,0]`, also from
config text) give RSSI `-inf` and the line `"rssi":-inf`, which is not JSON
and breaks `docs/radio-trace.schema.json`. (2) On a trace write error
(`EMU068`) the frames are already marked done: their lines are lost for good,
a new writer never gets them; docs do not say so. (3) R5 of 024 says every
frame as a JSON line, but a frame nobody hears (one node, or all tuned
elsewhere) gives no line.

## Requirements

- R1: Every trace line is valid JSON and matches the schema for all
  accepted configs (for example a position limit with `EMU064`, or a lowest
  RSSI written as a number).
- R2: After `EMU068` either the lines are written again to the next writer,
  or `docs/radio.md` states that they are lost.
- R3: `docs/radio.md` states what a frame without any receiver gives (no
  line); no trace format change without Henry.

## Edge cases and errors

- Position limit hit in config text: `EMU064` with the line number.

## Affected areas

- `bridge/src/radio/`, `docs/radio.md`, `bridge/tests/radio.rs`, `radio_docs.rs`.

## Out of scope

- Other parts of the radio model; protocol messages; trace fields.

## Decisions and assumptions

- 2026-12-11: found by cleanup 029 (review of emu#024), reproduced with a
  scratch program against `mspice_emu_bridge::radio` on `dev` (`41458e9`).
