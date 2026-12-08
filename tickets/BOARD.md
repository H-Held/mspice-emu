# Ticket board

Last updated: 2026-12-08. Rules: [README.md](README.md). Only the state on `dev`
counts.

| # | Title | Status | Difficulty | Locked by | Target | Needs |
|---|---|---|---|---|---|---|
| 005 | E1 AVR target (ATmega328P, Arduino Uno) with simavr | in-progress | hard | DennisPockrandt | dev | emu#004, emu#002 (both done) |
| 006 | E2 ESP32-S3 target with QEMU: base, GPIO, LEDC, UART | ready | expert | none | dev | emu#004, emu#002 (both done) |
| 007 | E3 STM32 targets (F4 and G0) with Renode | ready | hard | none | dev | emu#004, emu#002 (both done) |
| 008 | E7 FPGA / RTL target with Verilator | ready | hard | none | dev | emu#004, emu#002 (both done) |
| 009 | AVR target: `pwm` message for timer PWM, notice for long edge-only runs | blocked | hard | none | dev | emu#005 |
| 010 | Emulator errors as `bye` with the new draft code | blocked | medium | none | dev | MSpice#043 |

## Can start now

- 005: decision closed 2026-12-08 (1A, 2A, 3A). Code done on
  `ticket/005-avr-simavr`. Left: Linux-only compile of simavr tests (TC-005-2),
  merge `dev` (CI step), merge. WSL check passed on Henry's PC.
- 006, 007, 008: emu#004 (endpoint, child helper `bridge/src/child.rs`)
  and emu#002 (hygiene check, `scripts/fetch.sh`) on `dev` since 2026-12-08.
  They test against the emu#004 test client (`bridge/tests/client/`). MSpice
  SIL-01 does not block them; co-simulation with MSpice is a later joint test.

## Waiting (and why)

- 009: needs emu#005 on `dev` (Henry 2026-12-08: `pwm` after 005).
- 010: needs MSpice#043 (draft code for emulator errors) on MSpice `dev`.

## Stale locks

None.

None.

## Test changes

- TC-005-1 (on `ticket/005-avr-simavr`): atmega328p no longer `planned`.
- TC-005-2 (on `ticket/005-avr-simavr`): simavr tests compile only on Linux.
  Entries stay after archiving.
