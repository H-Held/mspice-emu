# 007 - E3 STM32 targets (F4 and G0) with Renode - Eval

## Setup

Linux or Windows. Rust 1.100.0. Nothing external is committed. From the repo
root:

```sh
sh scripts/fetch-stm32.sh            # Renode, Arm toolchain into downloads/
sh scripts/build-examples-stm32.sh   # blink, pwm, adc, uart_echo for f4 and g0
cargo build --release --locked
```

Each check below runs once with `--target stm32f4` and once with
`--target stm32g0`. Without network or fetched files: `failed`, not skipped.
Test client: helper from emu#004.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `mspice-emu list-targets`; `serve --target stm32f4 --firmware downloads/examples/stm32/f4/blink.elf --listen tcp:127.0.0.1:0`, `hello`, `bye` | both STM32 targets `available`; handshake ok; no Renode process after `bye` |
| C2 | R1 | negative | start before the fetch | `error EMU008: target 'stm32f4' needs 'downloads/renode/renode'; run scripts/fetch-stm32.sh`, exit 1, stdout empty |
| C3 | R2 | positive | run `blink` for 1.6 s | edges on the output pin at 500000000000, 1000000000000, 1500000000000 ps, each +-1000000 ps |
| C4 | R2 | negative | `advance` to 100000000000 ps, then lower | no edge, `stopped` at exactly 100000000000; lower time: draft error, state unchanged |
| C5 | R3 | positive | run `pwm` for 3 periods | period 1000000000 ps, high time 250000000 ps, edges +-1000000 ps |
| C6 | R3 | negative | temp copy of the test with duty 30 % | test fails and names duty |
| C7 | R4 | positive | `value` 1.65 V, 0.0 V, 3.3 V | 2048 (+-1), 0, 4095 |
| C8 | R4 | negative | `value` 3.6 V; channel without mapped node | 4095; then `error EMU012: ADC channel <n> has no mapped node`, run stops, no hang |
| C9 | R5 | positive | send `A`,`B`,`C` | echoed in order; bit time 104187500 ps |
| C10 | R5 | negative | send a byte while the receiver is off | not echoed; `warning EMU022: UART RX byte 0x41 dropped, receiver disabled` |
| C11 | R6 | positive | `--firmware` with the example ELF | starts |
| C12 | R6 | negative | `--firmware nope.elf`; a text file; the G0 ELF on `stm32f4` | `error EMU019: firmware 'nope.elf' not found or not an ARM ELF`; `... is not for stm32f4`; exit 1; stdout empty |
| C13 | R7 | positive | `mspice-emu-hygiene check .`; `grep -rIl "STM32Cube\|stm32f4xx_hal" examples renode scripts` | hygiene exit 0; grep finds nothing |
| C14 | R7 | negative | temp copy: add `STM32CubeF4/x.c` and a file with `SLA0044` | `error HYG004: STM32CubeF4/x.c: vendor SDK directory 'STM32CubeF4' is not allowed; build against a downloaded copy` and `error HYG003: <file>:<line>: forbidden licence marker 'SLA0044'` |
| C15 | R8 | positive | `sh scripts/fetch-stm32.sh` twice | second run prints `fetch: <dest> already present` per file |
| C16 | R8 | negative | `sh scripts/fetch.sh <renode-url> <wrong-sha256> downloads/renode.tar.gz` | `error FETCH001: sha256 mismatch for downloads/renode.tar.gz: expected ..., got ...`, file removed |
| C17 | R9 | positive | read `renode/` headers and `THIRD_PARTY.md` | SPDX headers `GPL-2.0-or-later`; rows for Renode and Arm toolchain with `verify` where unsure |
| C18 | R9 | negative | temp copy: a `renode/x.cs` with `GPL-3.0-or-later` | `error HYG005: renode/x.cs: licence 'GPL-3.0-or-later' not allowed in this folder, expected 'GPL-2.0-or-later'` |
| C19 | R10 | positive | two runs of each example, diff event lists; `cargo test --workspace --release --locked` | byte-identical; tests pass |
| C20 | R10 | negative | run the Renode test group without the fetch | tests fail (not skipped) with `EMU008` text |
| C21 | R1 | negative | pretend a wrong Renode version in a temp copy of the pin | `error EMU020: Renode <found> found, <pinned> pinned; run scripts/fetch-stm32.sh` |

## Required tests

- all, with the fetched files present

## Done when

- All checks and required tests pass for both chips. Systems not run are named
  in `SUMMARY.md`.
