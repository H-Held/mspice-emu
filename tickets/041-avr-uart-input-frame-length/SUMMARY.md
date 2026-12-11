# 041 - Summary

- Result: done. `bits_per_frame` in `bridge/src/simavr.rs` counts start bit,
  data bits (5 to 9), parity bit (`E`, `O`) and stop bits (1, 2) of the
  format; same formula as `uart_bits_per_frame` in `simavr/bridge.c`
  (R1, R2). A format outside this grammar gives `EMU015`
  `UART input format '<format>' is not valid`, never a silent 11.
- Merged into: `dev` (by the main session)
- Version impact: Z
- Last complete progress: this branch, `tickets/041-avr-uart-input-frame-length/SUMMARY.md`

## Finding: the four protocol formats were already right

MSpice `docs/protocol/DRAFT.md` 9.10 allows only `8N1`, `8E1`, `8O1`, `8N2`;
the decoder rejects every other format with `P0010` before the adapter.
Old code: 8N1 10, all others 11, which is correct for these four (8N2 is 11,
not 12). Wrong values (11 for `5N1`, `7N1`, `8E2`, `9O2`) were reachable
only by direct adapter calls. The fix makes the length exact for the whole
grammar and removes the silent fallback.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-11 | Grammar data 5 to 9, `N`/`E`/`O`, stop 1 or 2 (ticket assumption), not only the four protocol formats | ticket R1; same lengths as the output side; ready if the protocol grows. Protocol change itself out of scope (MSpice first) |
| 2026-12-11 | Invalid format at the protocol: existing `P0010` (DRAFT.md names it); new integration test with `8X1`, `10N1`, `7N1`, empty | the ticket edge case asks for the protocol's error |
| 2026-12-11 | Invalid format at the adapter (unreachable through the protocol): `EMU015` (`Error::Emulator`), no new code | internal error; a new `EMU0xx` code for an unreachable path is not worth a code-list entry |
| 2026-12-11 | Line building moved into `uart_lines` (pure function) | exact cycle spacing testable without the simavr child |
| 2026-12-11 | `frame_bits` in `qemu.rs` and `renode.rs` (lenient parsers) not touched | out of the ticket's areas; same lengths for the four protocol formats; candidate for the next cleanup ticket (one shared function) |

## Tests

New: `bridge/src/simavr.rs` unit tests `frame_length_counts_start_data_parity_stop`,
`malformed_format_has_no_frame_length`, `input_bytes_are_one_frame_apart`
(exact cycles for 8N1, 8N2, 8E1, 8O1), `input_with_malformed_format_is_an_error`
(code and text). `cli/tests/avr.rs` (speed_medium):
`uart_input_of_every_protocol_format_reaches_the_firmware`,
`uart_input_with_malformed_format_is_rejected_with_p0010` (exact text,
exit 1, no hang). Helper `echo` now calls `echo_frames` (format, bytes per
event); existing expectations unchanged.

## Test changes

None.

## Found, not fixed (other ticket)

- An early stop at `t_e` inside a multi-byte `uart` input (start `t <= t_e`)
  discards the bytes after `t_e` (`discard_inputs_after` compares byte
  times). DRAFT.md section 7: inputs with `t <= t_e` stay applied, and the
  engine does not send them again, so these bytes are lost without an error.
  Seen with `uart_echo.hex`: one event `ABC` 8N2, echo of `A` at
  3144875000 ps stops early, `B` (3145833333 ps) and `C` are dropped. The
  QEMU and Renode adapters compare byte times the same way (not checked by a
  test).
