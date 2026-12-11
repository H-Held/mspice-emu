# 023 - Firmware upload simulation: serial bootloader, auto-reset, flash and boot

- Status: in-progress
- Difficulty: expert (ROM download mode in QEMU, strapping pins, esptool protocol over the simulated UART, timing of DTR/RTS)
- Task: none
- Requested by: Henry
- Locked by: DennisPockrandt
- Base: dev
- Branch: ticket/023-esp32-upload-simulation
- Merge into: dev
- Needs: none (emu#006 done)
- Related: 021 (also for `esp32`), 022 (flash size), MSpice#057 (circuit around the USB-UART bridge)
- Decision: none
- Version impact: Y

## Goal

Henry wants to simulate the upload itself: the auto-reset circuit
(DTR/RTS → EN/GPIO0), the ROM bootloader, writing flash and booting. Then a
wrong strapping resistor or a missing EN capacitor shows up before the board
is built.

## Requirements

- R1: The ESP32-S3 target samples its strapping pins (GPIO0, GPIO46, and
  the others of the datasheet) at the rising edge of EN from the engine's pin
  voltages, and enters download mode or normal boot like the chip.
- R2: In download mode the ROM serial protocol works over the simulated
  UART0: a host tool (`esptool.py` with a socket port, or the built-in
  `mspice-emu upload`) can sync, write flash, verify (MD5) and reset.
- R3: `mspice-emu upload <bin> --port <socket> [--baud <n>]` drives DTR/RTS
  as pin events to the engine, so the circuit's auto-reset transistors
  decide whether download mode is reached.
- R4: After upload and reset, the new firmware boots from the written flash
  in the same run.
- R5: Example `examples/esp32s3-upload/` with the usual two-transistor
  auto-reset circuit (MSpice netlist) passes; variant without the EN
  capacitor reports which step failed.

## Edge cases and errors

- Strapping pins sampled as invalid combination: `EMU050` `invalid strapping at EN rise: <pins>`.
- Host sends no sync within the ROM timeout: upload tool exit 1, `EMU051` `no sync from ROM bootloader within <n> ms`.
- Image larger than flash: `EMU052` `image <n> bytes larger than flash <m> bytes`.

## Affected areas

- `qemu/` hooks (strapping, download mode), `bridge/`, `cli/` subcommand `upload`, `examples/esp32s3-upload/`, docs, `CHANGELOG.md`.

## Out of scope

- USB-JTAG/USB-CDC download. Secure boot and flash encryption.

## Decisions and assumptions

- 2026-12-11: ESP32-S3 first; `esp32` after 021 with the same code (assumed).
- 2026-12-11: EMU050 to EMU059 reserved (assumed).
