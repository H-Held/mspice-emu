# Ticket board

Last updated: 2026-12-03. Rules: [README.md](README.md). Only the state on `dev`
counts.

| # | Title | Status | Difficulty | Locked by | Target | Needs |
|---|---|---|---|---|---|---|
| 002 | Licence hygiene check and pinned downloads | ready | medium | none | dev | none |
| 003 | Version info for compatibility checks | blocked | easy | none | dev | MSpice#004 |
| 004 | E0 protocol endpoint in bridge | blocked | hard | none | dev | MSpice#004 |
| 005 | E1 AVR target (ATmega328P, Arduino Uno) with simavr | blocked | hard | none | dev | emu#004, emu#002 |
| 006 | E2 ESP32-S3 target with QEMU: base, GPIO, LEDC, UART | blocked | expert | none | dev | emu#004, emu#002 |
| 007 | E3 STM32 targets (F4 and G0) with Renode | blocked | hard | none | dev | emu#004, emu#002 |
| 008 | E7 FPGA / RTL target with Verilator | blocked | hard | none | dev | emu#004, emu#002 |

## Can start now

- 002 Licence hygiene check and pinned downloads (ready).

## Waiting (and why)

- 003 waits for MSpice#004 (protocol draft on MSpice `dev`): needs the protocol
  version number and field names.
- 004 waits for MSpice#004: framing, messages, time model and error codes.
- 005, 006, 007, 008 wait for emu#004 (endpoint and child helper on `dev`) and
  emu#002 (hygiene check and `scripts/fetch.sh` on `dev`). Real emulators need
  both. MSpice SIL-01 does not block them: they test against the emu#004 test
  client. Co-simulation with MSpice is a later joint test.
- MSpice#002 is done (2026-12-02). New feature tickets need no
  `Needs: MSpice#002`.

## Stale locks

None.

## Open decisions

None.

## Test changes

None. Entries stay after archiving.
