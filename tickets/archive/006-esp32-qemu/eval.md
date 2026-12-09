# 006 - E2 ESP32-S3 target with QEMU: base, GPIO, LEDC, UART - Eval

## Setup

Linux or WSL (others: "not run"). Rust 1.100.0, build tools for QEMU. Nothing
external is committed. From the repo root:

```sh
sh scripts/fetch-esp32.sh            # QEMU source, ROM
sh scripts/build-qemu.sh             # patched qemu-system-xtensa into downloads/
sh scripts/build-examples-esp32.sh   # ESP-IDF fetched, flash images built
cargo build --release --locked
```

Without network or fetched files the checks that need them are `failed`, not
skipped. Test client: helper from emu#004.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `mspice-emu list-targets`; `serve --target esp32s3 --firmware downloads/examples/esp32s3/blink.bin --listen tcp:127.0.0.1:0`, client `hello`, `bye` | `esp32s3` is `available`; handshake ok; no `qemu-system-xtensa` process after `bye` |
| C2 | R1 | negative | `ps` check after killing the endpoint with the client mid-`advance` | QEMU child is gone within 5 s |
| C3 | R2 | positive | `sh scripts/build-qemu.sh`; `git status --short` | build ok; only `downloads/` changed (ignored); patches in `qemu/patches/` |
| C4 | R2 | negative | `sh scripts/fetch.sh <qemu-url> <wrong-sha256> downloads/qemu.tar.xz` | `error FETCH001: sha256 mismatch for downloads/qemu.tar.xz: expected ..., got ...`, file removed |
| C5 | R3 | positive | start with ROM present | machine boots to the example's first `edge` |
| C6 | R3 | negative | move the ROM away in a temp state, start | `error EMU008: target 'esp32s3' needs 'downloads/<rom>'; run scripts/fetch-esp32.sh`, exit 1, stdout empty, no QEMU process |
| C7 | R4 | positive | `cargo test -p mspice-emu-bridge --release --locked --test abi` | ABI 1 device model loads, all functions answer |
| C8 | R4 | negative | same test with a fixture model reporting ABI 2 | `error EMU016: ABI version mismatch: device model 2, bridge 1` |
| C9 | R5 | positive | run `blink` past boot (boot takes about 41 ms virtual time) | at least 10 `edge` on GPIO2, each within 10 us (10000000 ps) after a whole millisecond, 1 ms apart, levels alternate, first edge rising (decision 2026-12-09-006 point 2) |
| C10 | R5 | negative | `advance` to 500000000 ps; then to a time below | no edge, `stopped` at exactly 500000000; lower time gives the draft's error, state unchanged |
| C11 | R6 | positive | run `ledc` for 3 periods | period 200000000 ps +- 24414 ps, duty 50 % +- 1 timer tick; `pwm` message (if defined) says 5000 Hz |
| C12 | R6 | negative | fixture firmware configures LEDC but never starts the channel; run 1 ms | no `pwm` message and no `edge` on the LEDC pin; pin stays at idle level; no error |
| C13 | R7 | positive | send `A`,`B`,`C` over `uart` | echoed in order; bit time 8680556 ps; byte times within +-1 us of the exact baud |
| C14 | R7 | negative | send a byte while UART0 receiver is off | not echoed; the log shows the dropped byte; no hang (timeout 10 s) |
| C15 | R8 | positive | `mspice-emu-hygiene check .` | exit 0 |
| C16 | R8 | negative | temp copy: add `rom.elf`, `esp-idf/x`, a file with `SLA0044` | `HYG001`, `HYG004`, `HYG003` with exact texts of emu#002 |
| C17 | R9 | positive | `--firmware` with the built image | starts |
| C18 | R9 | negative | `--firmware README.md` | `error EMU018: firmware 'README.md' is not a valid ESP32-S3 flash image`, exit 1, stdout empty |
| C19 | R9 | negative | write to an unmodelled register (fixture firmware) | `warning EMU017: write to unmodelled register 0x<addr> ignored`, run continues |
| C20 | R10 | positive | `cargo test --workspace --release --locked` | pass; QEMU tests in `speed_medium`/`speed_slow` |
| C21 | R10 | negative | run QEMU test group without build | tests fail (not skipped) with `EMU008` text |
| C22 | R11 | positive | read `THIRD_PARTY.md` | QEMU, ESP-IDF, ROM rows with licence, `verify` where unsure |
| C23 | R11 | negative | temp copy: a `qemu/x.c` with `#include "sim_avr.h"` | `error HYG006: qemu/x.c:1: simavr (GPL-3.0) code must stay in simavr/` |
| C24 | all | positive | determinism: `blink`, `ledc`, `uart_echo` twice | identical event lists |
| C25 | all | negative | temp copy: change one expected time in a test | that test fails on its assertion |

## Required tests

- all, with the fetched files present

## Done when

- All checks and required tests pass. Measured tolerances in `SUMMARY.md`.
