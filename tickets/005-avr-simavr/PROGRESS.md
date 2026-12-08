# 005 - Progress

Updated: 2026-12-08 11:00 UTC

## State

Code done on `ticket/005-avr-simavr`. Linux: all checks pass that can run
here. Merge waits for
[decision](../../decisions/open/2026-12-08-005-avr-pwm-emu012.md)
(pwm message, EMU012 on the wire, test class). Windows/WSL not run.

## Next step

Henry answers the decision. Then: if 1B, add `pwm`; if 3B, move tests; run
all tests, `SUMMARY.md`, merge into `dev`.

## Decisions and assumptions

- 2026-12-08: the bridge program does not speak the protocol itself. It gets
  the emulator part as text lines (`simavr/bridge.c` header); framing,
  states, timeouts stay in `mspice-emu`. Why: one protocol implementation,
  tested once; GPL-3.0 part stays small. simavr/README said "speaks the
  MSpice protocol" (old text, rewritten).
- 2026-12-08: pins (computed after download): simavr 1.7
  `e7b3d5f0946e84fbe76a37519d0f146d162bbf88641ee91883b3970b02c77093`,
  avr-gcc 15.2.0-1 x64 Linux
  `d90765e6d975950afa235aa998122f97aae8b00504399068b6c9d0bf4994b0fe`.
- 2026-12-08: simavr default sleep waits on the wall clock. Replaced by
  `exact_sleep` (no wait; takes back simavr's extra cycle, so wake-up is at
  the timer cycle). Needed for R7.
- 2026-12-08: blink edges at n x 0.5 s + 1 cycle (62500 ps), inside R2.
  Exact 0 not possible: simavr 1.7 treats timer base cycle 0 as "not
  started" (`avr_timer.c`, `tov_base == 0`). Pad `START_PAD` = 226 measured
  for the pinned avr-gcc.
- 2026-12-08: `uart` `baud` = real rate rounded, `1e12 / bit time`: 9615
  for `UBRR0` = 103 (bit time exactly 104000000 ps). Nominal 9600 would give
  the engine a 0.16 % wrong bit time.
- 2026-12-08: ADC: simavr computes `mV * 1023 / AVcc`; the bridge gets
  `ceil(code * 5000 / 1023)` mV with `code = floor(V * 1024 / 5)` clamped
  0..1023, so results follow the datasheet formula.
- 2026-12-08: edge case "advance to the current time: allowed" conflicts
  with DRAFT 9.3 (`until` greater than `t_acc`, else `P0010`). Draft wins on
  the wire (C4). The adapter itself allows `advance(now)`.
- 2026-12-08: `EMU013`, `EMU014` are stderr warnings (`warning <code>: ...`);
  `EMU014` once per pin. `EMU015` = internal error of the bridge program.
  `--firmware` missing: `EMU006` exit 2.
- 2026-12-08: inputs go to the adapter at once and are scheduled as simavr
  cycle timers; after an early stop the adapter drops those after `t_e`.
  Input times are floored to whole cycles.
- 2026-12-08: `list-targets` status `not built` when the bridge program is
  missing (R1: `available` only when built).

## Ideas

- `pwm` message from timer registers (decision 1).
- WSL path for Windows users (`scripts/fetch-avr.ps1` calls WSL).

## Rejected approaches

- Exact blink edges by TCNT1 preload at cycle 0: simavr ignores the base.
- Parallel `make -j` of simavr: races in its makefile; serial build (45 s).

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --workspace --release --locked` | all suites ok; `avr`: 15 passed |
| `cargo test --workspace --release -- --skip speed_medium --skip speed_slow` | ok (no downloads needed) |
| `cargo clippy --workspace --all-targets --release` | no warnings |
| `cargo run -p mspice-emu-hygiene -- check .` | `hygiene: ok (115 files)` |

Checks (Linux):

| Check | Result |
|---|---|
| C1 | pass: `available`; one bridge child; gone after `bye` |
| C2, C19 | pass: `EMU008` text, exit 1, stdout empty (`missing_build_is_emu008`) |
| C3 | pass: PB1 edges at 500000062500, ... (+1 cycle), levels alternate |
| C4 | pass: `stopped` at 400000000000 horizon; backward `advance` gives `P0010` |
| C5 | pass: period 1024000000 ps, high time 260000000 ps exact; no `pwm` message (decision 1) |
| C6 | pass: duty 26 % in temp copy: fails with `duty: high time 260000000 ps, expected 266240000 ps (26 %)` |
| C7 | pass: 2.5 V gives 512, 0.0 V gives 0, 5.0 V gives 1023 |
| C8 | pass: 5.5 V gives 1023; unmapped channel: `error EMU012: ADC channel 0 has no mapped node`, exit 1, no hang (decision 2) |
| C9 | pass: echo A, B, C in order, after the input frame, baud 9615 |
| C10 | pass: `warning EMU013: UART RX byte 0x41 dropped, receiver disabled`, no echo |
| C11 | pass: HEX and ELF give identical events |
| C12 | pass: `nope.hex`, text file, atmega8 ELF (built at test time): exact `EMU011` texts, exit 1, stdout empty |
| C13 | pass: blink, pwm, uart_echo twice identical |
| C14 | pass: temp bridge copy with wall clock in edge times: two runs differ (diff exit 1); real bridge identical |
| C15 | pass: hygiene ok; `downloads/` ignored; THIRD_PARTY rows |
| C16 | pass: temp copy reports `HYG001` (`x.hex`), `HYG004` (`esp-idf`), `HYG006` (`qemu/h.c`), plus `HYG005` for the missing SPDX line |
| C17 | pass: `FETCH001` text, file removed |
| C18 | pass on Linux; simavr tests in `speed_medium` (decision 3) |

Time per test (release, 3 runs, ms): adc 1790, blink backward 1126, pwm 930,
hex/elf 645, blink 528, echo 440, others below 140; determinism 3140.

## Test changes

- TC-005-1: existing expectations for atmega328p (`planned`, help text,
  planned count) changed for R1/R6. Row in `docs/TEST_CHANGES.md`. Proof:
  status back to `planned` in a temp copy fails the list test.
- TC-005-2 (decision 2026-12-08-005 point 3): simavr tests and helpers in
  `cli/tests/avr.rs` compile only on Linux. Assertions unchanged. Comment at
  the test, row in `docs/TEST_CHANGES.md`, board. Proof: Linux still 15 `avr`
  tests and 103 in all, pass; Windows clippy clean.

## Open problems

- Windows/WSL: run by Henry 2026-12-08 (103 passed, two runs equal,
  `fetch-avr.ps1` exit 0).
- Licences in `THIRD_PARTY.md` still `verify` (simavr header scan done).
