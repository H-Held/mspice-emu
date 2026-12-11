# 038 - ESP32-S3: GPIO32 to GPIO48 as plain outputs are reported

- Status: in-progress
- Difficulty: medium (QEMU patch, register offsets of bank 1, tests with own firmware)
- Task: none
- Requested by: Lucas (ultrasonic board simulation of 2026-12-11)
- Locked by: DennisPockrandt
- Base: dev
- Branch: ticket/038-esp32s3-gpio-bank1-outputs
- Merge into: dev
- Needs: none
- Related: 040 (same QEMU GPIO files, merge early), 021
- Decision: none
- Version impact: Z

## Goal

`esp32_gpio_refresh` in `qemu/patches/0001-mspice-emu-hooks.patch` skips
every pin >= 32 that is a plain GPIO output (`if (pin >= 32 || ...)
continue;`). The ESP32-S3 has GPIO0 to GPIO48; `GPIO_OUT1_REG`,
`GPIO_ENABLE1_REG` and their W1TS/W1TC registers are not modelled. A
firmware that drives GPIO36 or GPIO40 with `gpio_set_level` produces no
`edge` message, without warning. The ultrasonic board drives nSLEEP of the
motor driver on GPIO40 and the fan cut-off on GPIO36.

A working local patch exists: `hint/0006-gpio-bank1-lokal.patch` (in this
folder, written against emu `dev` `f84a221`, all 237 tests that ran stayed
green). Use it as a start, not as the result.

## Requirements

- R1: A plain output on any of GPIO32 to GPIO48 (where the S3 has the pin)
  gives `edge` messages like GPIO0 to GPIO31 (time, level, reset to low).
- R2: Reads of `GPIO_OUT1_REG`, `GPIO_ENABLE1_REG` and `GPIO_IN1_REG`
  return the modelled state; W1TS/W1TC work.
- R3: Pins the S3 does not have (GPIO22 to GPIO25) stay unreported, as today.
- R4: EN low clears bank 1 like bank 0.

## Edge cases and errors

- ESP32 (classic, emu#021) has GPIO32 to GPIO39 input only: no change there.
- Pin routed through the GPIO matrix (`func_out_sel` not GPIO_OUT): unchanged.

## Affected areas

- `qemu/patches/` (new patch or 0001), `bridge/src/qemu.rs` pin list if
  needed, a test firmware in `examples/` that toggles GPIO40, `cli/tests/`.

## Out of scope

- GPIO inputs and ADC of the S3 (EMU-04).

## Decisions and assumptions

- 2026-12-11: found in the ultrasonic board co-simulation; patch tested in
  the Docker volume only.
