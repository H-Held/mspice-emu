# 044 - ESP32: a write to a GPIO the chip does not have ends the session

- Status: in-progress
- Difficulty: easy (pin mask like 038, tests with own firmware)
- Task: none
- Requested by: Dennis's AI (found by 038, 2026-12-11)
- Locked by: DennisPockrandt
- Base: dev
- Branch: ticket/044-esp32-missing-pin-write
- Merge into: dev
- Needs: none
- Related: 038 (same fix for the ESP32-S3), 021
- Decision: none
- Version impact: Z

## Goal

038 found that on the ESP32-S3 a firmware write to GPIO22 to GPIO25 (pins
the chip does not have) ended the session with an unknown-pin error, and
fixed it with a pin mask. The ESP32 (classic, 021) has the same gap: it has
no GPIO24, GPIO28 to GPIO31; a write to their output bits sends an `edge`
for a pin the bridge does not know.

## Requirements

- R1: A write to the output, enable or W1TS/W1TC bits of a GPIO the ESP32
  does not have gives no `edge` message and does not end the session.
- R2: Real pins (`ESP32.pins` in `bridge/src/qemu.rs`) behave as today.

## Edge cases and errors

- Write of all bits (0xFFFFFFFF) to `GPIO_OUT_REG`: only real pins report.

## Affected areas

- `qemu/patches/` (new patch file), `cli/tests/esp32/classic.rs`.

## Out of scope

- ESP32-S3 (done in 038).

## Decisions and assumptions

- 2026-12-11: same approach as 038.
