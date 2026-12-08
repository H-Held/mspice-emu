# 005 - E1 AVR target (ATmega328P, Arduino Uno) with simavr - Eval

## Setup

Linux or WSL for simavr (other systems: say "not run"). Rust 1.100.0.
Nothing external is committed. Fetch and build, from the repo root:

```sh
sh scripts/fetch-avr.sh              # simavr source, avr-gcc, avr-libc into downloads/
sh scripts/build-examples-avr.sh     # blink, pwm, adc, uart_echo into downloads/
cargo build --release --locked
```

Without network or fetched files the checks that need them are `failed`, not
skipped. Test client: `bridge/tests` helper from emu#004 with a fake MSpice
side that answers `sample` with a fixed voltage per node.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `mspice-emu list-targets`; `mspice-emu serve --target atmega328p --firmware downloads/examples/avr/blink.hex --listen tcp:127.0.0.1:0` | `atmega328p` is `available`; handshake works; stop with `bye` leaves no `mspice-emu-simavr` process |
| C2 | R1 | negative | before the build: `mspice-emu serve --target atmega328p ...` | `error EMU008: target 'atmega328p' needs 'downloads/simavr/mspice-emu-simavr'; run scripts/fetch-avr.sh`, exit 1, stdout empty |
| C3 | R2 | positive | client: run `blink` for 2.1 s (2100000000000 ps) | `edge` on PB1 at 500000000000, 1000000000000, 1500000000000, 2000000000000 ps, each +-62500 ps, levels alternate |
| C4 | R2 | negative | client: `advance` to 400000000000 ps | no edge, `stopped` exactly at 400000000000; then `advance` to a time below it gives the draft's error and state is unchanged |
| C5 | R3 | positive | client: run `pwm` for 3 periods | rising edges 1024000000 ps apart, high time 260000000 ps, all +-62500 ps; `pwm` message (if defined) says 976.5625 Hz, duty 25.390625 % |
| C6 | R3 | negative | same run, expected value changed in a temp copy of the test (duty 26 %) | the test fails and names frequency or duty |
| C7 | R4 | positive | client answers `value` 2.5 V, 0.0 V, 5.0 V on the ADC node | firmware reports 512 (+-1), 0, 1023 |
| C8 | R4 | negative | `value` 5.5 V; ADC channel without mapped node | 1023 (saturated); then `error EMU012: ADC channel <n> has no mapped node`, run stops, no hang |
| C9 | R5 | positive | client sends `A`,`B`,`C` over `uart` with 1040000000 ps spacing | echo `uart` messages `A`,`B`,`C` in order; first start bit time = send time + firmware latency, bit time 104000000 ps |
| C10 | R5 | negative | client sends a byte before the firmware enabled the receiver | not echoed; `warning EMU013: UART RX byte 0x41 dropped, receiver disabled` |
| C11 | R6 | positive | `--firmware` with a HEX and with an ELF of the same program | identical event lists |
| C12 | R6 | negative | `--firmware nope.hex`; a text file; an ELF built for another chip (fixture built at check time) | `error EMU011: firmware 'nope.hex' not found or not a valid AVR image` (and `... is not for atmega328p` for the third), exit 1, stdout empty |
| C13 | R7 | positive | run `blink`, `pwm`, `uart_echo` twice, diff event lists | byte-identical |
| C14 | R7 | negative | temp copy: let the bridge use wall-clock time for one event | diff of the two runs fails |
| C15 | R8 | positive | `mspice-emu-hygiene check .`; `git status --short downloads` | exit 0; `downloads/` untracked and ignored; `THIRD_PARTY.md` rows for simavr and avr-gcc/avr-libc present |
| C16 | R8 | negative | temp copy: add `x.hex` and `esp-idf/a` and a `#include "sim_avr.h"` in `qemu/h.c` | hygiene reports `HYG001`, `HYG004`, `HYG006` with exact texts of emu#002 |
| C17 | R8 | negative | `sh scripts/fetch.sh <simavr-url> <wrong-sha256> downloads/simavr.tar.gz` | `error FETCH001: sha256 mismatch for downloads/simavr.tar.gz: expected ..., got ...`, file removed |
| C18 | R9 | positive | `cargo test --workspace --release --locked` | pass; simavr tests sit in `speed_medium`/`speed_slow` |
| C19 | R9 | negative | run the simavr test group without the build | tests fail (not skipped) with `EMU008` text |
| C19a | R9 | positive | CI run of the branch on Windows, Linux, macOS | all three `Test` jobs green; Linux job ran the simavr tests |
| C19b | R9 | negative | Windows or macOS: `mspice-emu serve --target atmega328p --firmware <hex>` | exit 1 with the `EMU008` text; test exists and passes there |

## Required tests

- all, with the fetched files present

## Done when

- All checks and required tests pass. Licences marked `verify` in
  `THIRD_PARTY.md` checked or still marked in `SUMMARY.md`.
