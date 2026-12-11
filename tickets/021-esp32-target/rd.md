# 021 - ESP32 (classic) target with QEMU: base, GPIO, LEDC, UART

- Status: in-progress
- Difficulty: hard (second Xtensa target in the Espressif QEMU fork; reuse of the ESP32-S3 hooks with other register maps)
- Task: E2
- Requested by: Henry
- Locked by: DennisPockrandt
- Base: dev
- Branch: ticket/021-esp32-target
- Merge into: dev
- Needs: none (emu#006 done)
- Related: 022 (memory model for both), 023 (upload), emu#006 (ESP32-S3 target as pattern)
- Decision: none
- Version impact: Y

## Goal

Henry wants both ESP32 and ESP32-S3. Today only `esp32s3` is a target.
This ticket adds the classic ESP32 with the same features as emu#006.

## Requirements

- R1: Target `esp32` in `mspice-emu targets` with pins GPIO0..39 (input-only
  34..39 marked), UART0..2, LEDC.
- R2: Same device hooks as emu#006 (GPIO edges, LEDC PWM as `pwm`, UART as
  `uart`), with ESP32 register maps; conformance with the protocol draft.
- R3: Examples `blink` and `uart_echo` build for `esp32` (ESP-IDF, pinned
  version as for the S3 examples) and pass the same tests as on `esp32s3`.
- R4: ROM image download like the S3 one (pinned URL and hash, `fetch.sh`).

## Edge cases and errors

- Output on an input-only pin (34..39): endpoint `P0010` `invalid value for 'pin' in 'pinmap': GPIO<n> is input-only on esp32`.
- ROM hash mismatch: existing fetch error code and text.

## Affected areas

- `qemu/` hooks, `bridge/src/target.rs`, `bridge/src/qemu.rs`, `examples/`, `scripts/fetch.sh`, docs, `CHANGELOG.md`.

## Out of scope

- Wi-Fi/BLE (025–027), memory model (022).

## Decisions and assumptions

- 2026-12-11: Same feature set as emu#006 (assumed); MCPWM, RMT, ADC as follow-ups if needed.
