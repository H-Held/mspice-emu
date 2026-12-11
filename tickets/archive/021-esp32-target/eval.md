# 021 - ESP32 (classic) target with QEMU - Eval

## Setup

Commands from `docs/TESTING.md`; `scripts/fetch.sh` for QEMU and ROM.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `mspice-emu targets` | lists `esp32` next to `esp32s3` |
| C2 | R1 | negative | pinmap GPIO34 as output on `esp32` | `P0010` `invalid value for 'pin' in 'pinmap': GPIO34 is input-only on esp32` |
| C3 | R2, R3 | positive | `blink` on `esp32` with the test engine | edges at the period of the firmware ±1 µs |
| C4 | R3 | positive | `uart_echo` on `esp32` | echo bytes equal sent bytes |
| C5 | R2 | negative | `uart_echo` at the wrong baud rate on the engine side | received bytes differ (test expects mismatch) |
| C6 | R4 | positive | `scripts/fetch.sh` for esp32 ROM | hash matches pinned value |
| C7 | R4 | negative | temp copy with wrong pinned hash | existing fetch error code and text |
| C8 | R3 | negative | `blink` built for `esp32s3` run on target `esp32` | existing wrong-ELF error code and text |

## Required tests

- `all`

## Done when

- All checks pass on Linux CI; Windows state recorded in `SUMMARY.md`.
