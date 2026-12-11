# 022 - ESP32 and ESP32-S3 memory: RAM, SRAM, PSRAM, flash sizes and usage report

- Status: in-progress
- Difficulty: hard (module variants, memory regions in QEMU, heap high-water from the running firmware)
- Task: none
- Requested by: Henry
- Locked by: DennisPockrandt
- Base: dev
- Branch: ticket/022-esp32-memory-model
- Merge into: dev
- Needs: none (021 merged 2026-12-11)
- Related: 023 (upload writes flash), emu#006
- Decision: none
- Version impact: Y

## Goal

Henry wants to know before hardware whether firmware fits: internal SRAM,
RTC RAM, PSRAM and flash per module variant, and how much the running
firmware really uses.

## Requirements

- R1: Module variants in a data file: name, chip (`esp32`, `esp32s3`),
  internal SRAM, RTC fast/slow RAM, PSRAM (0, 2, 8 MB, octal or quad),
  flash size (4, 8, 16 MB). Config `module = "<name>"` per endpoint.
- R2: QEMU runs with the flash and PSRAM size of the module; access beyond
  the size behaves like the real chip (no silent extra memory).
- R3: Static report from the ELF and partition table: per region used and
  free bytes (IRAM, DRAM, RTC, flash app partition), as `mspice-emu mem
  <elf> --module <name> [--json]`.
- R4: Runtime report at the end of a run: heap free minimum (high-water) per
  capability (internal, SPIRAM), stack high-water of the main task when the
  firmware has the standard ESP-IDF hooks; written to the run log and JSON.
- R5: Overflow: app larger than its partition: `EMU040` `app image <n> bytes does not fit partition '<p>' of <m> bytes`.

## Edge cases and errors

- Unknown module name: `EMU041` `unknown module '<name>'; see 'mspice-emu modules'`.
- Firmware without heap hooks: runtime part says `heap: not reported (firmware lacks hooks)`, no error.
- PSRAM used by firmware but module has none: firmware sees no PSRAM (like the real chip); report notes it.

## Affected areas

- `qemu/` options, `bridge/` config, new module data file, `cli/` subcommands `mem` and `modules`, docs, `CHANGELOG.md`.

## Out of scope

- Cache timing, flash wear.

## Decisions and assumptions

- 2026-12-11: EMU040 to EMU049 reserved (assumed).
