# Ticket board

Last updated: 2026-12-08. Rules: [README.md](README.md). Only the state on `dev`
counts.

| # | Title | Status | Difficulty | Locked by | Target | Needs |
|---|---|---|---|---|---|---|
| 006 | E2 ESP32-S3 target with QEMU: base, GPIO, LEDC, UART | ready | expert | none | dev | emu#004, emu#002 (both done) |
| 007 | E3 STM32 targets (F4 and G0) with Renode | ready | hard | none | dev | emu#004, emu#002 (both done) |
| 008 | E7 FPGA / RTL target with Verilator | ready | hard | none | dev | emu#004, emu#002 (both done) |
| 009 | AVR target: `pwm` message for timer PWM, notice for long edge-only runs | ready | hard | none | dev | emu#005 (done) |
| 010 | Emulator errors as `bye` with the new draft code | blocked | medium | none | dev | MSpice#043 |
| 011 | Cleanup after 001 to 005 | in-progress | medium | DennisPockrandt | dev | none |
| 012 | Protocol trace: record every message, replay as test | ready | medium | none | dev | none |
| 013 | fetch.sh rejects a destination that ends in a slash | ready | easy | none | dev | none |
| 014 | simavr bridge reads the ELF device name only inside its section | ready | easy | none | dev | none |
| 015 | Endpoint keeps a sample that follows an output event | ready | medium | none | dev | none |
| 016 | Checkpoint and restore when the capability is offered | ready | medium | none | dev | none |
| 017 | Reply timeout also runs while a frame is partial | ready | medium | none | dev | none |

## Can start now

- 012: protocol trace (Henry, 2026-12-08: early). After cleanup 011.
- 011: cleanup after 5 merged tickets (001 to 005, emu#005 merged 2026-12-08).
  Goes before new feature tickets (WORKFLOW "Cleanup ticket").
- 006, 007, 008: emu#004 (endpoint, child helper `bridge/src/child.rs`)
  and emu#002 (hygiene check, `scripts/fetch.sh`) on `dev` since 2026-12-08.
  They test against the emu#004 test client (`bridge/tests/client/`). MSpice
  SIL-01 does not block them; co-simulation with MSpice is a later joint test.
- 009: emu#005 (AVR target with simavr) on `dev` since 2026-12-08.

## Waiting (and why)

- 010: needs MSpice#043 (draft code for emulator errors) on MSpice `dev`.

## Stale locks

None.

## Open decisions

None.

## Test changes

- TC-005-1 (emu#005, archived): atmega328p no longer `planned`.
- TC-005-2 (emu#005, archived): simavr tests compile only on Linux.
  Entries stay after archiving.
