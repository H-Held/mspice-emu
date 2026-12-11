# 014 - simavr bridge reads the ELF device name only inside its section

- Status: in-progress
- Difficulty: easy (bounded copy, test firmware)
- Task: none
- Requested by: Henry (standing order, WORKFLOW.md "Cleanup ticket": bug found by 011)
- Locked by: DennisPockrandt
- Base: dev
- Branch: ticket/014-simavr-deviceinfo-bound
- Merge into: dev
- Needs: none
- Related: 011 (finding E2)
- Decision: none
- Version impact: Z

## Goal

`elf_device` in `simavr/bridge.c` checks only that the start of the device
name lies inside the section (`d_size`); `snprintf("%s")` then reads up to a
NUL. An ELF whose `.note`/deviceinfo string table has no NUL makes the bridge
read past the section buffer.

## Requirements

- R1: The copy is bounded by the section end (for example `%.*s` with the
  remaining length).
- R2: A malformed ELF without NUL gives the existing bad-firmware error
  (`EMU011`), no crash.
- R3: Valid firmware (HEX, ELF) behaves as before (AVR tests).

## Edge cases and errors

- Name exactly at the section end: empty name, existing error path.

## Affected areas

- `simavr/bridge.c`; `cli/tests/avr.rs` (new negative case).

## Out of scope

- Other ELF checks.

## Decisions and assumptions

- 2026-12-08: found by review, not reproduced (low severity).
