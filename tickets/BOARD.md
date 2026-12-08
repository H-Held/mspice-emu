# Ticket board

Last updated: 2026-12-08. Rules: [README.md](README.md). Only the state on `dev`
counts.

| # | Title | Status | Difficulty | Locked by | Target | Needs |
|---|---|---|---|---|---|---|
| 005 | E1 AVR target (ATmega328P, Arduino Uno) with simavr | in-progress | hard | DennisPockrandt | dev | emu#004, emu#002 (both done) |
| 006 | E2 ESP32-S3 target with QEMU: base, GPIO, LEDC, UART | ready | expert | none | dev | emu#004, emu#002 (both done) |
| 007 | E3 STM32 targets (F4 and G0) with Renode | ready | hard | none | dev | emu#004, emu#002 (both done) |
| 008 | E7 FPGA / RTL target with Verilator | ready | hard | none | dev | emu#004, emu#002 (both done) |

## Can start now

- 005, 006, 007, 008: emu#004 (endpoint, child helper `bridge/src/child.rs`)
  and emu#002 (hygiene check, `scripts/fetch.sh`) on `dev` since 2026-12-08.
  They test against the emu#004 test client (`bridge/tests/client/`). MSpice
  SIL-01 does not block them; co-simulation with MSpice is a later joint test.

## Waiting (and why)

- None.

## Stale locks

None.

## Open decisions

None.

## Test changes

None. Entries stay after archiving.
