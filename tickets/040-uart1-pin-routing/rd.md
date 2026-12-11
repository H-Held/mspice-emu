# 040 - ESP32-S3: UART1 messages carry the pins of the GPIO matrix routing

- Status: in-progress
- Difficulty: medium (read routing from the matrix, map signals to pins)
- Task: none
- Requested by: Lucas (ultrasonic board simulation of 2026-12-11)
- Locked by: DennisPockrandt
- Base: dev
- Branch: ticket/040-uart1-pin-routing
- Merge into: dev
- Needs: none
- Related: 038 (same QEMU GPIO files, merge early)
- Decision: none
- Version impact: Z

## Goal

`bridge/src/qemu.rs` names UART1 always `GPIO17` (TX) and `GPIO18` (RX)
(`UART_PINS`). Firmware routes UART1 freely through the GPIO matrix; on the
ultrasonic board it runs on IO3/IO46, and GPIO17/GPIO18 are push buttons.
The engine then sees UART traffic on the button pins, and a `uart` input on
`GPIO46` does not reach UART1. Same for UART0 when it is moved away from
GPIO43/GPIO44.

## Requirements

- R1: `uart` output messages of UART n carry the pin that
  `GPIO_FUNCn_OUT_SEL_CFG` routes the U*n*TXD signal to; default pins when
  not routed.
- R2: `uart` input on a pin reaches the UART whose RXD signal
  `GPIO_FUNC*_IN_SEL_CFG` takes from that pin.
- R3: Rerouting at run time takes effect from the next byte.
- R4: A `uart` input on a pin no UART listens on: warning `EMU014`-like
  once (reuse the code if it fits, record the decision).

## Edge cases and errors

- TX routed to two pins: messages on both (assumed).
- `cli/README.md` text "UART1: TX `GPIO17`, RX `GPIO18`" becomes "default".

## Affected areas

- `bridge/src/qemu.rs`, the QEMU patch with the UART hooks, `cli/README.md`,
  tests with a firmware that maps UART1 to GPIO3/GPIO46.

## Out of scope

- UART2; baud detection.

## Decisions and assumptions

- 2026-12-11: found in the ultrasonic board co-simulation on emu `dev`
  `f84a221`.
