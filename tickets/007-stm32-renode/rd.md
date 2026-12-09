# 007 - E3 STM32 targets (F4 and G0) with Renode

- Status: in-progress
- Difficulty: hard (Renode runtime, C# endpoint plugin, two chips, no ST code allowed)
- Task: E3
- Requested by: Henry
- Locked by: DennisPockrandt
- Base: dev
- Branch: ticket/007-stm32-renode
- Merge into: dev
- Needs: emu#004 (protocol endpoint and child helper merged on dev), emu#002 (hygiene check and `scripts/fetch.sh` merged on dev)
- Related: MSpice SIL-01, emu#005, emu#006
- Decision: none
- Version impact: Y

## Goal

Targets `stm32f4` and `stm32g0` run firmware in Renode. Same example set as
the AVR target: blink, PWM, ADC, UART. No ST library, header or startup file
enters the repository or the build.

## Requirements

- R1: `list-targets` shows `stm32f4` and `stm32g0` as `available` when Renode
  is fetched. `mspice-emu serve --target <id> --firmware <elf>` starts Renode
  headless as a child process (emu#004) with an endpoint plugin from
  `renode/`. Both chips run on the default internal 16 MHz clock (HSI):
  1 cycle = 62500 ps.
- R2 (blink): example `blink`: TIM2 output compare toggle on CH1, prescaler
  15 (1 MHz tick), ARR and CCR1 499999: edges every 500000000000 ps, each
  within 1 timer tick (1000000 ps).
- R3 (PWM): example `pwm`: TIM3 CH1 PWM mode 1, prescaler 15, ARR 999, CCR1
  250: period 1000000000 ps (1 kHz), duty 25 %, edges within 1 timer tick
  (1000000 ps).
- R4 (ADC): example `adc`: 12 bit, reference 3.3 V. 1.65 V gives 2048 within
  1 LSB, 0.0 V gives 0, 3.3 V gives 4095. Above 3.3 V: 4095. Channel without
  mapped node: `error EMU012: ADC channel <n> has no mapped node`, run stops
  (same code as AVR, decision 2026-12-09-007 point 4).
- R5 (UART): example `uart_echo`: USART2, 9600 baud with `BRR` 1667 (bit
  time 1667 / 16 MHz = 104187500 ps). TX bytes become `uart` messages with
  time stamps, RX bytes reach the firmware, echo works. Byte sent while the
  receiver is off: dropped, `warning EMU022: UART RX byte 0x<hh> dropped,
  receiver disabled`.
- R6 (firmware): ELF only. Missing or invalid: `error EMU019: firmware
  '<path>' not found or not an ARM ELF`. ELF for the other chip family:
  `error EMU019: firmware '<path>' is not for stm32f4` (or `stm32g0`).
- R7 (no ST code): examples under `examples/stm32/` use an own register header
  and an own startup and linker script, written from the reference manuals.
  No ST package (STM32Cube, HAL/LL, CMSIS device headers) is fetched or
  committed. Nothing under SLA0044 anywhere. Hygiene (emu#002) passes.
- R8 (fetch): `scripts/fetch-stm32.sh` and `.ps1` fetch Renode (pinned
  release, SHA-256) and the Arm embedded toolchain (pinned, SHA-256) with
  `scripts/fetch.sh` into `downloads/`. Examples are built by
  `scripts/build-examples-stm32.sh` into `downloads/`. Missing files:
  `EMU008`. No `.elf`, `.bin` or toolchain file is committed.
- R9: Renode platform files in `renode/` are own files (`GPL-2.0-or-later`,
  SPDX header). Shipped Renode platforms are referenced by name, not copied.
  `THIRD_PARTY.md` rows: Renode (MIT, `verify` third-party parts), Arm
  toolchain (GPL with runtime exception, newlib, `verify`).
- R10: Determinism: two runs give the same event list. Renode tests are in
  `speed_medium`/`speed_slow`. Missing build or Renode: failed, not skipped.

## Edge cases and errors

- Renode not found or wrong version: `EMU008` / `error EMU020: Renode
  <found> found, <pinned> pinned; run scripts/fetch-stm32.sh`.
- Renode exits at start: `EMU010` (emu#004).
- `advance` to the current time (`until` = `t_acc`): `P0010`, as DRAFT.md
  section 7 (decision 2026-12-09-006 point 3).
- Firmware writes an unmodelled register: one log line, no stop `(assumed)`.

## Affected areas

- `renode/` (platform files, endpoint plugin), `bridge/src/target.rs`,
  `examples/stm32/`, `scripts/fetch-stm32.*`, `scripts/build-examples-stm32.sh`,
  `THIRD_PARTY.md`, `docs/PLAN.md`, `CHANGELOG.md`.

## Out of scope

- Other STM32 families, PLL clocks, DMA, I2C, SPI, CAN, USB. HAL/LL based
  firmware (users may build against ST code themselves, emu never ships it).
- Checkpoints (E4).

## Decisions and assumptions

- 2026-12-03: Renode counts instructions, it is not cycle exact like simavr.
  The PLAN says "same example set as E1" including 1 CPU cycle. Here timer
  output limits are in timer ticks (R2, R3). CPU-driven edges are not
  required to be cycle exact. (assumed, differs from PLAN E3, flagged)
- 2026-12-03: no ST code at all, so SLA0044 never applies. The cost is own
  register definitions for two chips.
- 2026-12-03: pins and hashes are chosen by the worker after download.
- 2026-12-03: needs a .NET or Mono runtime or Renode's bundled one. Windows
  and Linux are checked, macOS "not run" unless available. (assumed)
