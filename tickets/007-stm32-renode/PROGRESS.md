# 007 - Progress

Updated: 2026-12-09

## State

Code, tests and docs done on `ticket/007-stm32-renode` (based on
`ticket/006-esp32-qemu`, merged in: line protocol helper, stopper, EMU010
during the run). Decision 2026-12-09-007 closed and built (see Open). Merge
waits for the shared CI job `emulators` in `.github/` (Henry's file; YAML
sent 2026-12-09) and for the 006 merge.

Local run (Linux, 12 cores): `cargo test --workspace --release --locked`
167 passed, 0 failed (stm32: 22 tests, about 105 s). Clippy clean on Linux
and `x86_64-pc-windows-gnu`, `cargo fmt` clean, hygiene ok. Windows and
macOS not run (Renode portable fetched for Linux only).

## Design

- Renode 1.17.1 portable as child process (`--disable-gui --console
  --plain -e ...`, all standard streams closed). The endpoint
  `renode/MspiceEndpoint.cs` (compiled by Renode at start) connects back to
  mspice-emu on 127.0.0.1 and speaks the line protocol of
  `bridge/src/line_child.rs` (times in ps). Every output stops the
  emulation thread until the next `run`.
- Own models (`renode/Stm32Timer.cs`, `Stm32Adc.cs`, `Stm32Usart.cs`) in
  place of Renode's TIM2..TIM5 (F4) / TIM2, TIM3 (G0), ADC, USART1/2:
  Renode's timer counts ARR ticks per period (hardware ARR + 1), its UARTs
  send without line time and the F4 one delays RX bytes by an extra frame.
- Scheduled actions that start inside an MMIO access can fire a few cycles
  early (CPU time seen there lags): the endpoint re-checks and waits.
- RX byte: dropped (EMU022) unless the receiver is on at the start bit and
  at the stop bit.
- Unmodelled register writes: Renode's "Unhandled write to offset" warnings
  (own models log the same) go out as `log EMU017 write to unmodelled
  register <peripheral>+<offset> ignored`, once per register; synchronous
  logging set through reflection.
- ELF check: ELF32 LE, EM_ARM, `Tag_CPU_arch` v7-M/v7E-M (F4) or
  v6-M/v6S-M (G0). Renode version from `Renode.deps.json`.

## Measurements (both chips)

- blink: edges at 499999750000, 999999750000, 1499999750000 ps (start of
  TIM2 750 ns after reset, first match at CNT 499999), periods exact.
- pwm: period 1000000000 ps, high 250000000 ps, exact.
- adc: 1.65 V -> 2048, 0 V -> 0, 3.3 V -> 4095, 3.6 V -> 4095.
- uart_echo: bit time 104187500 ps (baud 9598), echo start bit 6 to 10
  cycles after the received stop bit; TX bytes one frame apart.

## Eval

| Check | State |
|---|---|
| C1 | pass (`serve_starts_and_stops_renode`) |
| C2 | pass (`missing_renode_is_emu008`) |
| C3 | pass (`blink_toggles_pa5_every_half_second_{f4,g0}`) |
| C4 | pass (`quiet_horizon_then_backward_advance_is_rejected`) |
| C5 | pass (`pwm_has_period_and_high_time_of_the_timer_{f4,g0}`) |
| C6 | pass (manual: expected high 300 us -> fails with "duty: high time 250000000 ps, expected 300000000 ps") |
| C7, C8 | pass (`adc_converts_engine_voltages`, `adc_channel_without_node_stops_with_emu012`) |
| C9 | pass (`uart_echo_returns_bytes_in_order`) |
| C10 | pass (`uart_byte_before_receiver_on_is_dropped_with_emu022`) |
| C11 | pass (every speed_medium test starts with the example ELF) |
| C12 | pass (`invalid_firmware_is_emu019`, `firmware_for_the_other_chip_is_emu019`) |
| C13 | pass (hygiene ok, grep finds nothing) |
| C14 | pass (manual temp copy: HYG004 STM32CubeF4, HYG003 SLA0044) |
| C15 | pass (second run: `fetch: ... already present` per file) |
| C16 | pass (manual: FETCH001, file removed) |
| C17 | pass (SPDX headers; THIRD_PARTY rows with `verify`) |
| C18 | pass (manual temp copy: HYG005 for `renode/x.cs` GPL-3.0-or-later) |
| C19 | pass (`two_runs_give_identical_event_lists_{f4,g0}`, workspace tests) |
| C20 | pass (without fetch: EMU008 text, tests fail) |
| C21 | pass (`other_renode_version_is_emu020`, unit test) |

Edge case "advance to the current time: allowed": built as DRAFT.md
(`P0010`), test `advance_to_the_current_time_is_p0010`; follows decision
2026-12-09-006 point 3.

Negative checks: Renode's own timer in the F4 platform -> blink test fails
(edge 1 at 999998000000 ps); old target list and help text -> the changed
tests fail (TC-007-1, TC-007-2).

## Test changes

- TC-007-1: STM32 targets no longer `planned`, `rtl_verilator` planned,
  wider `list-targets` columns (commit 9e74a19).
- TC-007-2: help line names ELF for the STM32 targets (commit 9e74a19).

## Open

- Decision [2026-12-09-007](../../decisions/closed/2026-12-09-007-stm32-ci-codes.md)
  closed: 1A (shared CI job `emulators`), 2A, 3A with id `rtl_verilator`,
  4B: `EMU012` for every target, `EMU021` free. Built so on 2026-12-09.
- Windows: `scripts/fetch-stm32.ps1` and `renode.exe` path not run.
- Before finishing: remove the test symlinks in `downloads/` (avr, simavr,
  esp32, examples/avr, examples/esp32s3; git-ignored).

## Next step

Henry commits the job `emulators`; after the 006 merge: merge `dev` into
this branch, CI, SUMMARY, archive, merge.
- 2026-12-09: CI run 48306511952, job `emulators`:
  `two_runs_give_identical_event_lists_f4` timed out (`no 'stopped' after
  'advance', got Timeout`, `STEP` 10 s): 17 Renode sessions at once overload
  the 4 core runner. `speed_medium` tests now take one of 2 slots
  (`renode_slot`) before they start Renode; expectations unchanged (own
  tests, not on `dev`). Local: 17 passed in 144 s.

