# 039 - After `mspice-emu upload` QEMU ends with EMU010 instead of booting the new firmware

- Status: in-progress
- Difficulty: medium (cause unclear: `-no-reboot` against reset by EN or by RTC)
- Task: none
- Requested by: Lucas (ultrasonic board simulation of 2026-12-11)
- Locked by: DennisPockrandt
- Base: dev
- Branch: ticket/039-upload-hard-reset-boots
- Merge into: dev
- Needs: none
- Related: 023 (upload), 038
- Decision: none
- Version impact: Z

## Goal

`cli/README.md` says after `upload`: "The new firmware boots in the same
run." It does not. The upload itself works (249 856 bytes at 921 600 Bd,
MD5 OK), then the hard reset (RTS low for 100 ms, EN low, EN high) follows
and about 120 ms later the endpoint reports
`error EMU010: '.../qemu-system-xtensa' exited with code 0 during the run`.
Same with the repo's own `uart_echo` firmware as image.

Suspect: QEMU runs with `-no-reboot` (`bridge/src/qemu.rs`), so a guest
reset requested by the ROM or the second-stage bootloader (RTC/system
reset after the flash boot) ends QEMU instead of restarting.

Log: `hint/upload_mit_c20.txt` (in this folder).

## Requirements

- R1: After `upload` and the hard reset, the uploaded firmware boots in the
  same run: its first UART0 output and its pin changes arrive as messages.
- R2: A guest reset by panic or watchdog during the normal run still ends
  with EMU010 as today (reason of `-no-reboot`), or the decision to change
  that is recorded in `decisions/`.
- R3: `examples/esp32s3-upload/` runs end to end and its README shows the
  boot output of the new firmware.

## Edge cases and errors

- Hard reset with EN high less than the ROM needs: same behaviour as the
  real chip (no boot), no EMU010.

## Affected areas

- `bridge/src/qemu.rs`, `qemu/patches/0005-esp32s3-chip-enable-strapping.patch`
  or a new patch, `cli/tests/` upload test, `examples/esp32s3-upload/`.

## Out of scope

- Upload protocol steps (work).

## Decisions and assumptions

- 2026-12-11: seen on emu `dev` `f84a221` with the board co-simulation
  (`cosim/upload.py`) and with `uart_echo`.
