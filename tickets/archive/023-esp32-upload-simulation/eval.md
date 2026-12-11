# 023 - Firmware upload simulation - Eval

## Setup

Commands from `docs/TESTING.md`; MSpice with `--cosim` (MSpice#057) for C6/C7, else the test engine.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | GPIO0 low at EN rise | UART0 prints the ROM download-mode banner |
| C2 | R1 | negative | GPIO0 high at EN rise | normal boot of the flashed app |
| C3 | R1 | negative | invalid strapping combination | `EMU050` `invalid strapping at EN rise: ...` |
| C4 | R2 | positive | `mspice-emu upload blink.bin` | sync, write, MD5 verify ok; exit 0 |
| C5 | R2 | negative | upload without download mode | exit 1, `EMU051` `no sync from ROM bootloader within ... ms` |
| C6 | R3, R5 | positive | `examples/esp32s3-upload/` with auto-reset circuit | upload ok, app boots (R4: blink edges after reset) |
| C7 | R5 | negative | same without EN capacitor | upload fails with `EMU051`, report names the reset step |
| C8 | R2 | negative | image 20 MB on 8 MB flash | `EMU052` `image ... larger than flash ...` |
| C9 | R3 | negative | circuit with DTR/RTS not connected | no download mode, `EMU051` |
| C10 | R4 | positive | after upload of a new `blink` with another period | edges at the new period ±1 µs |
| C11 | R4 | negative | upload aborted after half the image | MD5 verify fails, old app still boots or ROM reports invalid image |

## Required tests

- `all`

## Done when

- All checks pass; docs and CHANGELOG (Y).
