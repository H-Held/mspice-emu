# 033 - Radio: a closed node receives nothing more

- Status: in-progress
- Difficulty: easy (state flag, two errors)
- Task: none
- Requested by: Henry (standing order, WORKFLOW.md "Cleanup ticket": bug found by 029)
- Locked by: DennisPockrandt
- Base: dev
- Branch: ticket/033-radio-closed-node
- Merge into: dev
- Needs: none
- Related: 029 (finding F10), 024
- Decision: none
- Version impact: Z

## Goal

After `Medium::close(node)` the node still receives: trace lines say `ok`
and its queue grows without limit (drained only by another `close`). `send`
from a closed node gives the misleading `EMU067` text "ends after the
largest time". Repro: close b, a sends 3 frames: 3 `ok` lines to b, a second
`close(b)` returns 3 deliveries.

## Requirements

- R1: A closed node gets no deliveries and no trace lines for frames that
  start after its close time; its queue does not grow.
- R2: `send`, `advance` or `tune` of a closed node is an error with its own
  stable text (code from the reserved range EMU060 to EMU069 if free,
  otherwise decide and record).

## Edge cases and errors

- `close` twice: second call returns an empty list, no error (assumed;
  record the decision).

## Affected areas

- `bridge/src/radio/medium.rs`, `docs/radio.md`, `bridge/tests/radio.rs`.

## Out of scope

- Other parts of the radio model; protocol messages; trace fields.

## Decisions and assumptions

- 2026-12-11: found by cleanup 029 (review of emu#024), reproduced with a
  scratch program against `mspice_emu_bridge::radio` on `dev` (`41458e9`).
