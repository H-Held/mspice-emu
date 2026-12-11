# 042 - Summary

- Result: done. `simavr/bridge.c` sets simavr's `cycles_per_byte` of USART0
  to the real frame (`uart_cycles_per_bit() * uart_bits_per_frame()`, from
  `UBRR0`, `U2X0`, `UCSR0C`) before each RX byte and each TX byte. 1000
  back-to-back 8N1 bytes at 115200 baud reach the firmware complete, in
  order, without drift. A byte that does not fit into simavr's RX FIFO gives
  `log EMU033 UART RX byte 0x<b> lost, receiver overrun` (serve: `warning
  EMU033: ...`); simavr's own raw overrun message on stderr is suppressed.
- simavr itself is not patched (no question to Henry needed).
- Merged into: `dev` (by the main session)
- Version impact: Z
- Last complete progress: this branch, `tickets/042-simavr-uart-parity-bit/SUMMARY.md`

## Measurement (R1)

Firmware `cli/tests/avr/uart_echo_115200.c` (UBRR0 = 16, U2X0: 136 cycles
per bit, 117647 baud, echo loop). Engine: 1000 bytes 8N1 at 115200 baud
back to back (1388.9 cycles per byte), bridge program driven directly.

| Bridge | Echoed | Lost (simavr overrun) | Echo spacing | Lag first / last byte |
|---|---|---|---|---|
| before (030 + 031, simavr frame 11 bits = 1496 cycles) | 526 | 474, first at byte 118 | 2999 cycles | 3002 / 848311 cycles |
| after | 1000, in order | 0 | 1388.9 cycles | 1372 / 1374 cycles |

Why 2999 before: simavr's TX pump also uses the 11-bit frame and sets UDRE
only after it, and its RX "reading too fast" check then holds RXC back; the
echo loop runs at about 2 frames per byte. With the real frame both match
the line rate.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-11 | Correct simavr's frame time at run time from the bridge program, not pacing input bytes | gives the real timing (RXC, UDRE, TXC) instead of delaying bytes; pacing would keep the 2-frame echo loop and still drift. No change to the simavr source, so no GPL-3.0 dependency patch and no question to Henry |
| 2026-12-11 | Find the USART0 module by walking `avr->io_port` (kind `uart`, name `0`); `DEFINE_FIFO(uint16_t, uart_fifo)` in the bridge for `uart_fifo_isfull` | simavr 1.7 has no API for the frame time or FIFO state; the bridge is built against the pinned 1.7 headers, so the struct layout matches |
| 2026-12-11 | Set before each RX byte (`apply_uart`) and each TX byte (`uart_out`, called from simavr's UDR write before the TX pump is armed) | simavr recomputes `cycles_per_byte` only on a `UBRR0L` write; these two points cover every frame |
| 2026-12-11 | RX overrun: warning `EMU033` per lost byte (new code, first free after `EMU032`), firmware still sees `DOR0` | ticket R2 option "EMU0xx names the overrun"; a real AVR loses the byte too (DOR), so pacing would hide a firmware fault. simavr's FIFO (63 bytes) is deeper than the real 2-byte buffer; not modelled |
| 2026-12-11 | simavr's own `RX buffer overrun, lost char=...` message filtered in `quiet_logger` | `EMU033` replaces it; the raw message writes the byte as a character to stderr |
| 2026-12-11 | Edge case "single bytes far apart: timing unchanged": no pacing delay, but RXC now comes 1 real frame after the start bit (8N1: 10 bit times, was 11) | the 11-bit RXC was the same simavr error; existing echo tests (`echo > input + 10 bit times`) pass unchanged |
| 2026-12-11 | Tests in `cli/tests/avr.rs` drive the bridge program directly (helpers of 030) plus one `serve` test | exact cycles, no protocol stops; firmware built by the test from `cli/tests/avr/` |

## Tests

New (`cli/tests/avr.rs`, speed_medium, Linux):
`uart_1000_back_to_back_bytes_at_115200_all_echoed_in_step` (all bytes, every
echo within 1360 to 1495 cycles after its input),
`uart_rx_overrun_is_emu033_per_lost_byte` (firmware `uart_sink.c` never
reads; 70 bytes: exactly bytes 63 to 69 named, stderr empty),
`uart_rx_overrun_is_a_warning_of_serve` (same through the protocol, exact
stderr). All three fail with the bridge before the fix, the other 26 AVR
tests pass with both.

Comment-only changes: doc comment of `back_to_back` (030) and the UDRE
comment in `cli/tests/avr/uart_parity.c` (031) no longer say "11 bit";
expectations unchanged.

## Test changes

None.

## Not verified, open points

- A `UBRR0L` write between two bytes makes simavr use its own 11-bit frame
  until the next RX or TX byte (pump intervals in between).
- 9 data bits (`UCSZ02`): `uart_frame()` of the bridge reads data bits 5 to
  8 only (existing, 031); not changed.
