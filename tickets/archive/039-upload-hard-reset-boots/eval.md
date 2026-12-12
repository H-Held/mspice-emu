# 039 - After `mspice-emu upload` QEMU ends with EMU010 instead of booting the new firmware - Eval

## Setup

ESP32-S3 QEMU set up, `cargo build --release --locked`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `serve --serial` with blink, `upload` of `uart_echo`, then send `abc` on UART0 | `abc` echoed after the hard reset, no EMU010 |
| C2 | R3 | positive | `examples/esp32s3-upload/` as in its README | boot output of the new firmware in the event list |
| C3 | R2 | negative | firmware that panics during the run | EMU010 as before (or recorded decision) |
| C4 | R1 | negative | upload with wrong MD5 (corrupt image) | EMU053 as before, no boot |

## Required tests

- all

## Done when

- All checks and required tests pass.
