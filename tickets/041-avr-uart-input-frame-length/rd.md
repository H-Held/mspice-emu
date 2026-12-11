# 041 - AVR UART input: frame length for every format, not only 8N1

- Status: in-progress
- Difficulty: easy (one function, tests with the existing UART fixtures)
- Task: none
- Requested by: Dennis's AI (found while fixing 031, 2026-12-11)
- Locked by: DennisPockrandt
- Base: dev
- Branch: ticket/041-avr-uart-input-frame-length
- Merge into: dev
- Needs: none
- Related: 031 (output side), 042
- Decision: none
- Version impact: Z

## Goal

`bits_per_frame` in `bridge/src/simavr.rs` spaces the bytes of a UART input
event. It gives 10 bits for `8N1` and 11 bits for every other format, so
`7N1` (9 bits), `8N2` (11), `8E2` (12) or `5N1` (7) bytes are spaced wrong:
too early or too late for the firmware's receiver.

## Requirements

- R1: The byte spacing of a UART input is start bit + data bits + parity
  bit (E/O, none for N) + stop bits of its `format` (5 to 9 data bits, N/E/O,
  1 or 2 stop bits), times the bit time of its `baud`.
- R2: The output side (`uart_bits_per_frame` in `simavr/bridge.c`, 031) and
  the input side give the same frame length for the same format.

## Edge cases and errors

- Unknown or malformed format (`8X1`, `10N1`, empty): the error the draft
  protocol names for an invalid UART event, never a silent 11.

## Affected areas

- `bridge/src/simavr.rs`, `cli/tests/avr.rs`.

## Out of scope

- simavr's own receiver timing (042).

## Decisions and assumptions

- 2026-12-11: format grammar as in MSpice `docs/protocol/DRAFT.md` (assumed:
  data bits 5 to 9, parity N/E/O, stop 1 or 2).
