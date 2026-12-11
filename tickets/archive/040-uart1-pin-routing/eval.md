# 040 - ESP32-S3: UART1 messages carry the pins of the GPIO matrix routing - Eval

## Setup

ESP32-S3 QEMU set up, `cargo test --workspace --locked`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | firmware with UART1 TX on GPIO3 sends `hi` | `uart` message on `GPIO3` |
| C2 | R1 | negative | same firmware | no `uart` message on `GPIO17` |
| C3 | R2 | positive | input `abc` on `GPIO46`, firmware echoes UART1 | `abc` on `GPIO3` |
| C4 | R4 | negative | input on `GPIO18` (not routed) | warning once, no crash |
| C5 | R1 | positive | firmware without routing (defaults) | messages on GPIO17/GPIO18 as before |

## Required tests

- all

## Done when

- All checks and required tests pass.
