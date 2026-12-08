# 005 - Summary

- Result: done. Target `atmega328p` (ATmega328P, Arduino Uno) with simavr
  1.7: `mspice-emu serve --target atmega328p --firmware <hex|elf>`. Own
  GPL-3.0 bridge program `simavr/bridge.c` (text lines, no protocol), adapter
  `bridge/src/simavr.rs`. GPIO edges, timer PWM as edges, ADC through
  `sample`/`value`, UART both ways. Cycle-exact time without wall clock.
  Pinned downloads `scripts/fetch-avr.sh` (simavr, avr-gcc 15.2.0), four own
  example firmwares `examples/avr/`.
- Merged into: `dev`
- Version impact: Y
- Last complete progress: `PROGRESS.md` on the ticket branch (2026-12-08),
  replaced by this summary.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-08 | Bridge program speaks text lines; protocol, states, timeouts stay in Rust | one protocol implementation; GPL-3.0 part stays small |
| 2026-12-08 | simavr sleep replaced by `exact_sleep` (no wall clock wait) | R7 determinism |
| 2026-12-08 | Blink edges at n x 0.5 s + 1 cycle; `START_PAD` 226 | simavr 1.7 treats timer base 0 as "not started"; inside R2 |
| 2026-12-08 | `uart` `baud` = real rate 9615 (`1e12 / bit time`) | nominal 9600 gives a 0.16 % wrong bit time |
| 2026-12-08 | ADC: bridge gets `ceil(code * 5000 / 1023)` mV, `code = floor(V * 1024 / 5)` clamped | simavr computes `mV * 1023 / AVcc`; result follows the datasheet |
| 2026-12-08 | `advance` to the current time: `P0010` on the wire | DRAFT 9.3 wins; engine rule in MSpice#043 |
| 2026-12-08 | `EMU013`, `EMU014` stderr warnings (`EMU014` once per pin), `EMU015` bridge error, missing `--firmware` `EMU006` exit 2 | rd edge cases |
| 2026-12-08 | `list-targets`: `not built` without bridge program | R1 |
| 2026-12-08 | Henry, decision 2026-12-08-005: 1A edges only, `pwm` in emu#009; 2A `EMU012` on stderr without `bye`, draft code via MSpice#043 and emu#010; 3A simavr tests in `speed_medium`, compiled only on Linux | [decision](../../../decisions/closed/2026-12-08-005-avr-pwm-emu012.md) |

## Rejected approaches

- Exact blink edges by TCNT1 preload at cycle 0: simavr ignores the base.
- Parallel `make -j` of simavr: races in its makefile; serial build (45 s).

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --workspace --release --locked` (Linux, after merge of `dev`) | 103 passed, 0 failed; `avr`: 15 passed |
| same without `downloads/` (clean worktree, fast tests) | pass; `speed_medium` fails with `EMU008` (C19) |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, Linux and `--target x86_64-pc-windows-gnu`; `cargo fmt --check` | exit 0 |
| `mspice-emu-hygiene check .` | `hygiene: ok (121 files)` |
| WSL on Henry's PC (2026-12-08) | 103 passed, two runs equal, `fetch-avr.ps1` exit 0 |
| CI run 48062875699 on `da85789` (ubuntu-24.04, macos-15, windows-2025) | all 4 jobs success; Linux ran `avr` 15 passed (C19a) |

Checks C1 to C18 passed on Linux; details and timings in the last
`PROGRESS.md` (commit `da85789`). C19b:
`missing_build_is_emu008` runs on all three systems.

## Test changes

- TC-005-1: atmega328p no longer `planned` (`cli/tests/cli.rs`,
  `bridge/tests/target.rs`). Proof: status back to `planned` fails the list
  test.
- TC-005-2: simavr tests in `cli/tests/avr.rs` compile only on Linux
  (decision point 3). Assertions unchanged.

## Not verified, open points

- Licences in `THIRD_PARTY.md` still `verify` (simavr header scan done).
- `pwm` message and notice for long edge-only runs: emu#009.
- Emulator errors as `bye`: MSpice#043, emu#010.
