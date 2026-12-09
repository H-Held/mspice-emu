# 020 - ESP32-S3 demo firmware - Eval

## Setup

Linux with the emu fetch scripts (QEMU, ESP-IDF) as for emu#006.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1, R2 | positive | build `examples/esp32s3/demo` | `esp32s3-demo.elf` produced, exit 0 |
| C2 | R4 | positive | `cargo test --release --locked -p mspice-emu --test esp32 -- demo` | 20 edges, period 2 ms ±1 % (toggle 1 ms), `tick` lines in order |
| C3 | R4 | positive | input edge at 5 ms | exactly one `btn` line after 5 ms |
| C4 | R4 | negative | no input edge | no `btn` line |
| C5 | R3 | positive | CI run on branch | artifact `esp32s3-demo.elf` present |
| C6 | R5 | positive | link check `examples/README.md` | valid |
| C7 | R1 | negative | falling edge only on GPIO4 | no `btn` line |
| C8 | R2 | negative | `git diff origin/dev -- examples/esp32s3/sdkconfig.defaults` | empty (shared defaults unchanged) |
| C9 | R3 | negative | temp copy without `examples/esp32s3/demo`, run CI build script | script fails and names `demo` |
| C10 | R5 | positive | link check `examples/README.md` | all links valid |
| C11 | R5 | negative | temp copy of `examples/README.md` with one broken link, link check | check fails and names the link |

## Required tests

- `all`

## Done when

- All checks pass, no file under `.github/` changed without decision.
