# 012 - Protocol trace - Eval

## Setup

`sh scripts/fetch-avr.sh && sh scripts/build-examples-avr.sh` (Linux or WSL).
Test client of emu#004.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | example `blink` with `--trace t.jsonl`, 2 s horizon | every sent and received message in the file, `seq` without gaps, `dir` correct |
| C2 | R1 | positive | C1 twice | files byte-identical |
| C3 | R2 | negative | C1 twice with `--trace-wall` | files differ only in `wall_ms` |
| C4 | R3 | positive | `uart_echo` with 1000 bytes input | `uart` messages complete, `truncated` absent |
| C5 | R3 | negative | same with `--trace-max-msg-bytes 64` | long messages cut, `truncated: true` |
| C6 | R4 | positive | `replay` of C1 trace with the same firmware | `replay ok: <n> messages`, exit 0 |
| C7 | R4 | negative | `replay` of C1 trace with firmware `pwm` | exit 1, names first differing `seq`, expected and got |
| C8 | R5 | positive | `trace stats t.jsonl --json` | counts per type equal C1 |
| C9 | edge | negative | `--trace` into a read-only folder | exit 1, `error EMU030: cannot write trace '<path>': <reason>`, no `hello` sent |
| C10 | edge | negative | replay with `--target` of another chip | exit 1, `error EMU031: trace is for target 'atmega328p', not '<b>'` |
| C11 | edge | negative | trace with a broken line | exit 1, `error EMU032: trace line <n> is not valid JSON` |

## Required tests

- all, including `speed_medium`.

## Done when

- All checks pass on Linux and in WSL; Windows and macOS CI green.
