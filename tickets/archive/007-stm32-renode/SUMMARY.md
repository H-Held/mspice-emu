# 007 - Summary

- Result: done. Targets `stm32f4` (STM32F401RE) and `stm32g0` (STM32G071RB)
  with Renode 1.17.1: GPIO edges, timer PWM as `pwm`, ADC through `sample`,
  USART both ways with line time, EMU008, EMU012, EMU017, EMU019, EMU020,
  EMU022.
- Merged into: `dev`
- Version impact: Y
- Last complete progress: `PROGRESS.md` on the ticket branch (`d0c5eec`),
  replaced by this summary.

## Result

- Renode portable as child process; endpoint `renode/MspiceEndpoint.cs`
  (compiled by Renode at start) connects back over 127.0.0.1 and speaks the
  line protocol of `bridge/src/line_child.rs`.
- Own models `renode/Stm32Timer.cs`, `Stm32Adc.cs`, `Stm32Usart.cs`.
- ELF check (ELF32 LE, EM_ARM, `Tag_CPU_arch` per chip), Renode version
  from `Renode.deps.json` (EMU020).
- Scripts `fetch-stm32.sh`, `build-examples-stm32.sh`; examples `blink`,
  `pwm`, `adc`, `uart_echo` for both chips.

## Decisions

- 2026-12-09, decision
  [2026-12-09-007](../../../decisions/closed/2026-12-09-007-stm32-ci-codes.md)
  (Henry): shared CI job `emulators`; `EMU012` for every target, `EMU021`
  free; id `rtl_verilator`.
- Own timer, ADC and USART models: Renode's timer counts ARR ticks per
  period (hardware ARR + 1), its UARTs send without line time and the F4
  one delays RX bytes by a frame.
- RX byte dropped (EMU022) unless the receiver is on at start and stop bit.
- 2026-12-09: at most 2 Renode sessions at once in the `speed_medium` tests:
  17 at once overloaded the CI runner (an `advance` answered later than the
  10 s `STEP`, run 48306511952).

## Rejected approaches

- Renode's own STM32 timers and UARTs (see above; with them the blink edge
  is at 999998000000 ps instead of 999999750000).

## Tests

| Command | Result |
|---|---|
| `cargo test --workspace --release --locked` (Linux, all emulators built) | all passed (stm32: 22 tests) |
| `cargo test -p mspice-emu --test stm32 -- speed_medium` with 2 slots | 17 passed, 144 s |
| `cargo fmt --all --check`; clippy Linux and `--target x86_64-pc-windows-gnu` | pass |
| Negative: Renode timer in the F4 platform; PWM high time 300 us expected; old target list | tests fail as expected |

CI run 48310728755 (`c649ffa`, `dev` with 006 merged in): all jobs success,
job `emulators` included.

Measured: blink edges at 499999750000 ps steps, PWM period and high time
exact, ADC 1.65 V -> 2048, UART bit time 104187500 ps (9598 baud).

## Test changes

- TC-007-1: STM32 targets no longer `planned`, `rtl_verilator` planned,
  wider `list-targets` columns.
- TC-007-2: help line names ELF for the STM32 targets.

## Open points

- Windows: `scripts/fetch-stm32.ps1` and the `renode.exe` path not run.
- 010 needs MSpice#043 and the 008 merge.
