# 030 - simavr bridge keeps every pending input beyond the simavr timer pool

- Status: in-progress
- Difficulty: medium (input queue rework in C, timing must stay exact)
- Task: none
- Requested by: Henry (standing order, WORKFLOW.md "Cleanup ticket": bug found by 029)
- Locked by: DennisPockrandt
- Base: dev
- Branch: ticket/030-simavr-input-timer-pool
- Merge into: dev
- Needs: none
- Related: 029 (finding F6), 005
- Decision: none
- Version impact: Z

## Goal

`simavr/bridge.c` registers one simavr cycle timer per pending UART byte
(`add_input`) and per pending pin level (`add_level`). simavr 1.7 has 64
timer slots (`MAX_CYCLE_TIMERS`), shared with the peripherals of the
firmware. When the pool is full, `avr_cycle_timer_register` only writes
`CYCLE: avr_cycle_timer_register: pool is full (64)!` to stderr and returns:
the input is lost without error, and the peripherals (UART transmitter,
timers) can no longer register their own timers, so the firmware stalls.

Reproduced on `dev` (`41458e9`) with `uart_echo.hex`: 40 UART bytes 20000
cycles apart give 39 echoed bytes (first one dropped with `EMU013`, receiver
not yet on); 100 bytes give 1 echoed byte and 38 `pool is full` lines.
The engine sends one `uart` message with many bytes in one `input`, so
`MAX_INPUTS` (4096) is the intended limit, not about 55.

## Requirements

- R1: Up to `MAX_INPUTS` pending UART bytes and up to `MAX_INPUTS` pending
  pin levels each reach the firmware at their cycle, in arrival order for the
  same cycle. The bridge uses at most one simavr timer per input kind (for
  example: a queue sorted by cycle, one timer for the earliest entry).
- R2: More than `MAX_INPUTS` pending: the existing errors, same code and
  text: `EMU015 too many pending UART bytes`, `EMU015 too many pending input
  levels`.
- R3: `discard <cycle>` removes exactly the pending inputs after `<cycle>`,
  as before.
- R4: The firmware peripherals keep working with many pending inputs (no
  `pool is full` on stderr).

## Edge cases and errors

- Input at a cycle in the past or now: applied at once, as before (delay 0).
- Discard of all pending inputs, then new inputs: all new ones arrive.

## Affected areas

- `simavr/bridge.c` (`add_input`, `add_level`, `discard_inputs`, timers);
  `cli/tests/avr.rs` (new tests).

## Out of scope

- simavr sources, the line protocol, other targets.

## Decisions and assumptions

- 2026-12-11: found and reproduced by cleanup 029 (protocol driven directly
  through `downloads/simavr/mspice-emu-simavr`).
