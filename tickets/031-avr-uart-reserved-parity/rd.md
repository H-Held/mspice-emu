# 031 - AVR UART: reserved parity mode gives the same format and frame length

- Status: in-progress
- Difficulty: easy (one decode in C, one test firmware setting)
- Task: none
- Requested by: Henry (standing order, WORKFLOW.md "Cleanup ticket": bug found by 029)
- Locked by: DennisPockrandt
- Base: dev
- Branch: ticket/031-avr-uart-reserved-parity
- Merge into: dev
- Needs: none
- Related: 029 (finding F7), 005
- Decision: none
- Version impact: Z

## Goal

`simavr/bridge.c` decodes `UPM0` of `UCSR0C` twice with different results
for the reserved value `01`: the `uart` message format says `N` (no parity),
but the frame length (`uart_bits_per_frame`, next start of the transmitter)
counts a parity bit. Two bytes sent back to back then lie one bit time
further apart than the format says.

## Requirements

- R1: `UPM0 = 01` is treated as no parity in both places: format `8N1`
  (for 8 data bits, 1 stop bit) and frame length 1 + data + stop bits.
- R2: The other modes (`00`, `10`, `11`) stay as they are.

## Edge cases and errors

- None beyond R1 (no error: a reserved mode is not rejected).

## Affected areas

- `simavr/bridge.c` (`uart_bits_per_frame`); test firmware under
  `examples/avr/` or a test that sets `UCSR0C`; `cli/tests/avr.rs`.

## Out of scope

- simavr's own UART model.

## Decisions and assumptions

- 2026-12-11: "no parity" for `01`, because the format already says `N` and
  the datasheet marks `01` reserved (assumed; found by cleanup 029, from
  reading the code).
