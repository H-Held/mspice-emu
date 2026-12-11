# 031 - Summary

- Result: done. `uart_bits_per_frame` in `simavr/bridge.c` counts a parity
  bit only for `UPM0` = 10 (even) and 11 (odd); reserved 01 is no parity in
  the format and in the frame length.
- Merged into: `dev` (by the main session)
- Version impact: Z
- Last complete progress: this branch, `tickets/031-avr-uart-reserved-parity/SUMMARY.md`

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-11 | `01` = no parity (as the ticket assumes) | format already says `N`; datasheet marks `01` reserved; no error for a reserved mode (ticket) |
| 2026-12-11 | Test firmware `cli/tests/avr/uart_parity.c` (parity mode by `-DUPM=`), built by the test with the fetched avr-gcc | the examples cover only 8N1 |
| 2026-12-11 | Firmware writes `UDR0` twice without waiting for `UDRE0` | simavr 1.7 sets `UDRE0` only after its own frame of 11 bits (it always counts a parity bit), so with the wait the bytes are never back to back and the bridge's frame length is not visible. Two writes at once are valid on the chip (transmit buffer plus shift register) |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --locked -p mspice-emu --test avr -- parity`, bridge from `origin/dev` | `uart_reserved_parity_mode_is_no_parity` FAILED: `left: ("8N1", 11)`, `right: ("8N1", 10)` (C2); `uart_parity_modes_keep_format_and_frame_length` ok |
| `cargo test --locked -p mspice-emu --test avr`, fixed bridge | `test result: ok. 18 passed; 0 failed` (C1, C3, C4) |
| `cargo test --workspace --locked --no-fail-fast` | all ok except `esp32.rs`, `rtl.rs`, `stm32.rs`: `EMU008` only (QEMU, Verilator, Renode not fetched in this worktree; CI runs them) |
| Docker `rust:1.100` clippy `-D warnings` | exit 0 |

New tests (`cli/tests/avr.rs`, Linux): `uart_reserved_parity_mode_is_no_parity`
(C1, C2), `uart_parity_modes_keep_format_and_frame_length` (C3: 8N1 10,
8E1 11, 8O1 11 bit times).

## Test changes

None.

## Not verified, open points

- `bits_per_frame` in `bridge/src/simavr.rs` (input side) gives 11 bits for
  every format other than `8N1` (for example `7N1`). Out of scope here (the
  ticket is about the output side), not changed.
