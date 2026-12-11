# 032 - Radio: `tune` takes effect at the node's time, not at settle time

- Status: in-progress
- Difficulty: medium (time model of the medium, determinism)
- Task: none
- Requested by: Henry (standing order, WORKFLOW.md "Cleanup ticket": bug found by 029)
- Locked by: DennisPockrandt
- Base: dev
- Branch: ticket/032-radio-tune-at-time
- Merge into: dev
- Needs: none
- Related: 029 (findings F8, F9), 024
- Decision: none
- Version impact: Z

## Goal

`Medium::tune` (`bridge/src/radio/medium.rs`) has no time. The tuned
channel is read when a frame is settled (`result`), not when the frame was on
the air. Whether a node hears a frame then depends on the order in which other
nodes call `advance` (breaks R4 of 024). Repro: nodes a, b; a sends on
channel 1 at 0 (ends 160 us); b advances to 1 ms, then `tune(b, ch6)`.
Advance a first: b gets the frame. Advance b, tune, then advance a: b never
gets it, trace empty. b listened on all channels for the whole frame.
Also `docs/radio.md` says random loss does not depend on call order, but
frame `seq` (and with it loss, trace `seq` and tie order) follows the order
of `send` calls.

## Requirements

- R1: A `tune` applies from the node's current horizon on. A frame counts
  for the receiver with the tuning that was valid during the frame (rule for
  a change inside a frame written in `docs/radio.md`).
- R2: Same `send`/`advance`/`tune` calls per node with the same times give
  the same trace and deliveries, whatever the order between nodes.
- R3: `docs/radio.md` states exactly what call order may change (`seq`
  numbering of frames sent at the same time), or `seq` is made independent
  of it.

## Edge cases and errors

- `tune` of an unknown node: `EMU065` as now.
- `tune(None)` after a channel: every channel again from the horizon on.

## Affected areas

- `bridge/src/radio/medium.rs`, `docs/radio.md`, `bridge/tests/radio.rs`.

## Out of scope

- Other parts of the radio model; protocol messages; trace fields.

## Decisions and assumptions

- 2026-12-11: found by cleanup 029 (review of emu#024), reproduced with a
  scratch program against `mspice_emu_bridge::radio` on `dev` (`41458e9`).
