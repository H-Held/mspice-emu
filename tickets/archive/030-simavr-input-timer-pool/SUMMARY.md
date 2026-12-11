# 030 - Summary

- Result: done. `simavr/bridge.c` keeps pending UART bytes and pin levels in
  one queue per kind (sorted by cycle, stable), each with at most one simavr
  timer for its first entry. Up to 4096 pending of each kind reach the
  firmware; no `pool is full`.
- Merged into: `dev` (by the main session)
- Version impact: Z
- Last complete progress: this branch, `tickets/030-simavr-input-timer-pool/SUMMARY.md`

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-11 | Two queues (UART, levels), one timer each, not one shared queue | ticket R1 names "one timer per input kind"; keeps the `EMU015` limits per kind (R2) unchanged |
| 2026-12-11 | Entry keeps engine `cycle` (for `discard`) and `when` = max(cycle, add cycle) | `discard` compares the engine cycle as before (R3); `when` is exactly the cycle the old per-input timer fired (delay 0 for the past) |
| 2026-12-11 | Next timer armed inside the callback at the absolute cycle (unsigned delay wraps when already due), not returned as the callback value | simavr calls a returned due cycle at once, before other due timers; arming keeps the global timer order of one timer per input. Check: 30 bytes, 20 levels, input in the past, `discard`: old and new bridge give byte-identical stdout and stderr |
| 2026-12-11 | Timer left as is when the first entry does not change | re-registering at the same cycle would move it behind other timers of that cycle |
| 2026-12-11 | Tests drive `downloads/simavr/mspice-emu-simavr` over its line protocol | the bug is in the C program; exact cycles, no protocol stops in between. Pin test with own firmware `cli/tests/avr/pin_echo.c` (PD2 to PB0), built by the test with the fetched avr-gcc |
| 2026-12-11 | C1 run ends 400000 cycles after the last input | simavr 1.7's receiver always counts a parity bit (`avr_uart_baud_write`: 11 bits per byte), so 200 back-to-back 8N1 bytes are echoed about 1640 cycles per byte late; simavr's model is out of scope (noted, not changed) |

## Rejected approaches

- Callback returns the next cycle to simavr: due entries would run before
  other due simavr timers (order change against the old behaviour).

## Tests

Before the fix (bridge built from `origin/dev`, same tests):
`uart_200_pending_bytes_all_echoed`, `pin_100_pending_levels_all_reach_the_firmware`,
`discard_drops_only_the_pending_bytes_after_its_cycle`,
`discard_of_all_pending_bytes_then_new_bytes_arrive` FAILED; the two `EMU015`
tests passed (limits unchanged, regression guard).

| Command | Result (summary line) |
|---|---|
| `cargo test --locked -p mspice-emu --test avr` (after the fix) | `test result: ok. 22 passed; 0 failed` |
| `cargo test --workspace --locked --no-fail-fast` (branch up to date with `origin/dev`) | all ok except `esp32.rs`, `rtl.rs`, `stm32.rs`: `EMU008` only (QEMU, Verilator, Renode not fetched in this worktree; CI runs them) |
| Docker `rust:1.100` `cargo clippy --workspace --all-targets --locked -- -D warnings` | exit 0 |

New tests (`cli/tests/avr.rs`, Linux): C1 `uart_200_pending_bytes_all_echoed`,
C2 `pin_100_pending_levels_all_reach_the_firmware`, C3
`uart_4097_pending_bytes_is_emu015`, C4 `pin_4097_pending_levels_is_emu015`,
C5 `discard_drops_only_the_pending_bytes_after_its_cycle`, edge case
`discard_of_all_pending_bytes_then_new_bytes_arrive`. C6: existing AVR tests
unchanged and pass.

## Test changes

None.

## Not verified, open points

- simavr's receiver counts 11 bits per byte for every frame format (simavr
  1.7 source); a sender at the full 8N1 rate fills simavr's RX FIFO over time.
  Not part of this ticket.
