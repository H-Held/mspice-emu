# Ticket board

Last updated: 2026-12-09. Rules: [README.md](README.md). Only the state on `dev`
counts.

| # | Title | Status | Difficulty | Locked by | Target | Needs |
|---|---|---|---|---|---|---|
| 006 | E2 ESP32-S3 target with QEMU: base, GPIO, LEDC, UART | in-progress | expert | DennisPockrandt | dev | emu#004, emu#002 (both done) |
| 007 | E3 STM32 targets (F4 and G0) with Renode | in-progress | hard | DennisPockrandt | dev | emu#004, emu#002 (both done) |
| 008 | E7 FPGA / RTL target with Verilator | in-progress | hard | DennisPockrandt | dev | emu#004, emu#002 (both done) |
| 009 | AVR target: `pwm` message for timer PWM, notice for long edge-only runs | ready | hard | none | dev | emu#005 (done) |
| 010 | Emulator errors as `bye` with the new draft code | blocked | medium | none | dev | MSpice#043, emu#007, emu#008 |
| 012 | Protocol trace: record every message, replay as test | ready | medium | none | dev | none |
| 013 | fetch.sh rejects a destination that ends in a slash | ready | easy | none | dev | none |
| 014 | simavr bridge reads the ELF device name only inside its section | ready | easy | none | dev | none |
| 015 | Endpoint keeps a sample that follows an output event | ready | medium | none | dev | none |
| 016 | Checkpoint and restore when the capability is offered | ready | medium | none | dev | none |
| 017 | Reply timeout also runs while a frame is partial | ready | medium | none | dev | none |
| 018 | Prebuilt emulator package for the installer | blocked | hard | none | dev | emu#006, emu#007, emu#008 |
| 019 | RTL on Windows without own build: evaluate two routes | blocked | medium | none | dev | emu#008 |

## Can start now

- 012: protocol trace (Henry, 2026-12-08: early). Cleanup 011 merged
  2026-12-08.
- 013 to 017: bugs found by cleanup 011 (fetch destination, ELF device name,
  sample after event, checkpoint capability, reply timeout).
- 006, 007, 008: emu#004 (endpoint, child helper `bridge/src/child.rs`)
  and emu#002 (hygiene check, `scripts/fetch.sh`) on `dev` since 2026-12-08.
  They test against the emu#004 test client (`bridge/tests/client/`). MSpice
  SIL-01 does not block them; co-simulation with MSpice is a later joint test.
- 009: emu#005 (AVR target with simavr) on `dev` since 2026-12-08.

## Waiting (and why)

- 010: needs MSpice#043 (draft code for emulator errors) on MSpice `dev`,
  and the merges of 007 and 008 (R1 names `EMU012` and `EMU026`).
- 006, 007, 008 merge: decisions closed on 2026-12-09. Before the merges:
  ticket texts as in the answers (007: `EMU012` for STM32, `rtl_verilator`;
  008: `rtl_verilator`, macOS `planned`, `$finish` edge case), and the shared
  CI job `emulators` in `.github/` (Dennis delivers the YAML, Henry's AI
  commits it). Merge order 006, 007, 008.

- 018, 019: refined 2026-12-09 (Dennis); `blocked` only by `Needs` (018:
  006, 007, 008 merged; 019: 008 merged), `ready` with those merges. Open
  point for 018: may the ESP32-S3 ROM image be shipped (edge case in
  `rd.md`). 019 needs a Windows machine (Dennis).

## Stale locks

None.

## Open decisions

None. Closed on 2026-12-09:
[006](../decisions/closed/2026-12-09-006-esp32-codes-boot-ci.md),
[007](../decisions/closed/2026-12-09-007-stm32-ci-codes.md),
[008](../decisions/closed/2026-12-09-008-rtl-licence-ci-finish.md).

## Test changes

- TC-005-1 (emu#005, archived): atmega328p no longer `planned`.
- TC-005-2 (emu#005, archived): simavr tests compile only on Linux.
- TC-006-1 (emu#006): esp32s3 no longer `planned`.
- TC-006-2 (emu#006): help names the esp32s3 flash image.
- TC-007-1 (emu#007): STM32 targets no longer `planned`; rtl_verilator
  planned; wider `list-targets` columns.
- TC-007-2 (emu#007): help names ELF for the STM32 targets.
- TC-008-1 (emu#008): `StartOptions` literal gets `..default()`.
- TC-008-2 (emu#008): rtl_verilator available except on Windows; `EMU002`
  checks Windows-only.
- TC-008-3 (emu#008): help names the rtl_verilator options.
  Entries stay after archiving.
