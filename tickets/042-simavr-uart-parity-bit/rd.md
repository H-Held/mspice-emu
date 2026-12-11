# 042 - simavr 1.7 UART counts a parity bit for every frame

- Status: in-progress
- Difficulty: medium (simavr behaviour, pacing in the bridge, measurement)
- Task: none
- Requested by: Dennis's AI (found while fixing 030, 2026-12-11)
- Locked by: DennisPockrandt
- Base: dev
- Branch: ticket/042-simavr-uart-parity-bit
- Merge into: dev
- Needs: none
- Related: 030, 031, 041
- Decision: none
- Version impact: Z

## Goal

simavr 1.7's own UART model always counts a parity bit (11 bits per byte),
also for 8N1. Back-to-back 8N1 input from MSpice therefore runs ahead of
simavr's receiver: in 030's 200-byte test the firmware's echoes fall about
1640 cycles per byte behind, and the test has to run 400000 cycles past the
last input. With a long stream the receiver can overrun (bytes lost without
an error).

## Requirements

- R1: Measure: does a back-to-back 8N1 stream of 1000 bytes at 115200 baud
  reach the firmware complete and in order? Record cycles per byte.
- R2: If bytes are lost: the bridge paces input bytes so that no byte is
  lost (for example at simavr's real frame length), and the trace says
  so; or `EMU0xx` names the overrun. No silent loss.
- R3: `THIRD_PARTY.md`/docs note the simavr behaviour and what the bridge
  does about it.

## Edge cases and errors

- Single bytes far apart: timing unchanged.

## Affected areas

- `simavr/bridge.c`, `bridge/src/simavr.rs`, `cli/tests/avr.rs`, docs.

## Out of scope

- Patching simavr itself (upstream; only if R2 cannot be met otherwise,
  then ask Henry: patch of a GPL-3.0 dependency).

## Decisions and assumptions

- 2026-12-11: none yet.
