# Ticket board

Last updated: 2026-12-08. Rules: [README.md](README.md). Only the state on `dev`
counts.

| # | Title | Status | Difficulty | Locked by | Target | Needs |
|---|---|---|---|---|---|---|
| 005 | E1 AVR target (ATmega328P, Arduino Uno) with simavr | blocked | hard | none | dev | emu#004, emu#002 (both done) |
| 006 | E2 ESP32-S3 target with QEMU: base, GPIO, LEDC, UART | ready | expert | none | dev | emu#004, emu#002 (both done) |
| 007 | E3 STM32 targets (F4 and G0) with Renode | ready | hard | none | dev | emu#004, emu#002 (both done) |
| 008 | E7 FPGA / RTL target with Verilator | ready | hard | none | dev | emu#004, emu#002 (both done) |
| 009 | AVR target: `pwm` message for timer PWM, notice for long edge-only runs | blocked | hard | none | dev | emu#005 |

## Can start now

- 006, 007, 008: emu#004 (endpoint, child helper `bridge/src/child.rs`)
  and emu#002 (hygiene check, `scripts/fetch.sh`) on `dev` since 2026-12-08.
  They test against the emu#004 test client (`bridge/tests/client/`). MSpice
  SIL-01 does not block them; co-simulation with MSpice is a later joint test.

## Waiting (and why)

- 005: code done on `ticket/005-avr-simavr` (Linux checks pass, see its
  `PROGRESS.md`). Merge waits for decision 2026-12-08-005 (pwm message,
  EMU012 on the wire, test class). WSL check 2026-12-08 on Henry's PC
  (Ryzen 5 5600): 103 passed, 2 runs equal; `scripts/fetch-avr.ps1` exit 0.
  Windows native: 12 simavr tests fail with EMU008 (expected), fast run green.
- 009: needs emu#005 on `dev` (Henry 2026-12-08: `pwm` after 005).

## Stale locks

None.

## Open decisions

- [2026-12-08-005-avr-pwm-emu012](../decisions/open/2026-12-08-005-avr-pwm-emu012.md):
  emu#005 `pwm` message, `EMU012` on the wire, `speed_medium` class.

## Test changes

- TC-005-1 (on `ticket/005-avr-simavr`): atmega328p no longer `planned`.
  Entries stay after archiving.
