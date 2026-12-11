# 036 - Radio: a microwave carrier on the band edge counts like a frame on the edge

- Status: in-progress
- Difficulty: easy (one comparison, docs)
- Task: none
- Requested by: Henry (standing order, WORKFLOW.md "Cleanup ticket": bug found by 029)
- Locked by: DennisPockrandt
- Base: dev
- Branch: ticket/036-radio-band-edge
- Merge into: dev
- Needs: none
- Related: 029 (finding F19), 024
- Decision: none
- Version impact: Z

## Goal

Band overlap is not consistent at the edge: a microwave carrier that only
touches the receiver band edge counts with full power (`f_lo <= f_hi` in
`microwave_hit`), frames and routers that touch an edge count 0
(`hi <= lo` in the band fraction, `physics.rs`). Repro: BLE 39 (2479..2481
MHz), sweep `[2481, 2490]`, 30 dBm: `interference`.

## Requirements

- R1: One rule for all sources: touching the band edge does not count
  (open interval), written in `docs/radio.md`.

## Edge cases and errors

- Carrier inside the band for any positive time: counts as now.

## Affected areas

- `bridge/src/radio/medium.rs`, `docs/radio.md`, `bridge/tests/radio.rs`.

## Out of scope

- Other parts of the radio model; protocol messages; trace fields.

## Decisions and assumptions

- 2026-12-11: found by cleanup 029 (review of emu#024), reproduced with a
  scratch program against `mspice_emu_bridge::radio` on `dev` (`41458e9`).
