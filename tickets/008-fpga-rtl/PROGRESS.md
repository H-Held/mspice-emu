# 008 - Progress

Updated: 2026-12-09

## State

Code, tests and docs done on `ticket/008-fpga-rtl` (based on `dev` with
`ticket/007-stm32-renode` merged in: line protocol helper, target list with
the planned `rtl_verilator`). Decision
[2026-12-09-008](../../decisions/closed/2026-12-09-008-rtl-licence-ci-finish.md)
closed and built on 2026-12-09 (see "Decision"). Merge waits for the shared
CI job `emulators` in `.github/` (Henry's file; YAML sent 2026-12-09) and
for the 006 and 007 merges.

Local run (Linux, 12 cores): `cargo test --workspace --release --locked`
189 passed, 0 failed (rtl: 14 tests, about 10 s with a warm build cache,
about 20 s cold). Note: with a Verilator build (`make -j12`) running at the
same time, 4 Renode blink tests of emu#007 ran into the client step timeout;
alone they pass. Clippy clean on Linux and `x86_64-pc-windows-gnu`, `cargo fmt`
clean, hygiene ok. Windows and macOS not run.

## Design

- `scripts/fetch-verilator.sh`: Verilator 5.054 source (SHA-256 pinned,
  `scripts/fetch.sh`), `autoconf`, `configure --prefix`, `make`, `make
  install` into `downloads/verilator/install/`, stamp `.mspice-sha256`.
  Man pages skipped (`VL_INST_MAN_FILES=`, no `help2man` needed). flex 2.7
  (Arch Linux) declares a virtual `yyread()` that Verilator's lexer does not
  define: the script appends a definition to `src/V3ParseLex.cpp` only when
  the system `FlexLexer.h` declares it (compile probe). Build about 5 min.
- `bridge/src/rtl.rs`: checks `--clock-hz` (whole ps half period) and the
  pins file (`EMU006 <file>:<line>: <reason>`) before Verilator is needed;
  `EMU008` without Verilator. Build in two passes: `verilator --cc` (port
  list from `Vtop.h`, `VL_IN8/VL_OUT8/VL_INOUT8/VL_INW` lines: `EMU023`,
  `EMU024`), then `--cc --exe --build` with `fpga/driver.cpp` and the
  generated port table `mspice_ports.h`. First `%Error` line of a failed
  build: `EMU025`. Build into a temp folder, renamed into
  `downloads/rtl-cache/<key>/` (key FNV-1a of design text and path, pins
  file, driver, Verilator stamp); a cached build skips Verilator.
- `fpga/driver.cpp` (GPL-2.0-or-later): line protocol of
  `bridge/src/line_child.rs`, times in ps. Clock 1 at 0 ps, toggles every
  half period; state at 0 ps evaluated first. `pin` inputs are applied
  before the first clock edge at or after their time; `discard` drops
  inputs after a time. After each clock edge the outputs are compared;
  changes go out as `edge` lines (pins-file order) and `stopped <t> event`.
  `$display` and Verilator messages go to stderr (fd 1 is redirected, the
  protocol keeps its own copy of stdout). `$finish` gives `error EMU026`.
- Target id: the draft allows only `a`-`z`, `0`-`9`, `_` in target ids;
  the list id is `rtl_verilator` too (decision point 6B), so the endpoint
  sends every list id unchanged. Test `target_ids_follow_the_draft_rule`.
- Windows: target stays `planned` (`EMU002`), `bridge/src/rtl.rs` is not
  compiled there.

## Measurements

- blink at 50 MHz: `led` edges at exactly 20000000, 40000000, ...
  100000000 ps (0 ps error); at 100 MHz at 10000000, 20000000 ps.
- echo: `in` high at 15000 ps gives `out` high at 20000 ps; `in` low at
  40000 ps (a rising edge) gives `out` low at 40000 ps.
- `$finish` at the third rising edge: `EMU026 ... at 60000 ps`.

## Eval

| Check | Result |
|---|---|
| C1 | pass: `serve_starts_and_stops_the_driver` (status `available`, handshake, wire id, no driver child after `bye`) |
| C2 | pass: `missing_verilator_is_emu008` (exit 1, stdout empty) |
| C3 | pass: unit test `pins_file_with_comments_is_parsed`; examples' pins files have comments |
| C4 | pass: `unknown_wide_and_inout_ports_are_emu023_emu024`, `bad_pins_line_is_emu006_with_file_and_line` (exit 2), unit tests |
| C5 | pass: `faster_clock_halves_the_times`, unit test `half_period_is_whole_ps_only` |
| C6 | pass: `clock_with_fractional_half_period_is_emu006` (exit 2) |
| C7 | pass: `blink_edges_are_exact_multiples_of_the_clock` |
| C8 | pass: `quiet_horizon_then_backward_advance_is_rejected` (`P0010`), `input_before_the_current_time_is_rejected` |
| C9 | pass: `input_takes_effect_at_the_next_clock_edge`; negative: driver with `<` instead of `<=` gives `out` low at 60000 ps, test fails |
| C10 | pass: fresh run of `scripts/fetch-verilator.sh` in a temp copy builds; second run prints `fetch: ... already present` and `already built` |
| C11 | pass: `syntax_error_and_vendor_primitive_are_emu025`; `scripts/fetch.sh` with zero SHA: `error FETCH001: sha256 mismatch for downloads/v.tar.gz: expected 000..., got 1865...`, file removed |
| C12 | pass: `hygiene: ok` |
| C13 | pass: BUFG: `error EMU025: design build failed: %Error-MODMISSING: <file>:3:3: Cannot find file containing module: 'BUFG'`; temp copy with `x.dcp`, `unisims/a.v`: `HYG001`, `HYG004` texts as eval |
| C14 | pass: `THIRD_PARTY.md` Verilator row (5.054, SHA, Artistic-2.0 route, `verify`), Icarus row "not used"; `fpga/driver.cpp` GPL-2.0-or-later |
| C15 | pass: temp copy `fpga/x.cpp` GPL-3.0-or-later: `error HYG005: fpga/x.cpp: licence 'GPL-3.0-or-later' not allowed in this folder, expected 'GPL-2.0-or-later'` |
| C16 | pass: full workspace run on Linux |
| C17 | pass (Linux part): without Verilator the RTL tests fail with the `EMU008` text (seen before the build); Windows and macOS part: test `rtl_verilator_is_planned_on_windows_and_macos`, compiled for `x86_64-pc-windows-gnu`, not run |
| C18 | pass: `two_runs_give_identical_event_lists` |
| C19 | pass: driver adding wall-clock ns to edge times: `two_runs_give_identical_event_lists` fails |
| C20 | pass: inout case in `unknown_wide_and_inout_ports_are_emu023_emu024` |

## Test changes

- TC-008-1: `bridge/tests/target.rs` `StartOptions` literal gets
  `..StartOptions::default()` (new fields).
- TC-008-2: rtl_verilator available on Linux only; `EMU002` checks on
  Windows and macOS, Linux checks `EMU006 needs '--design <file>'`
  (2026-12-09: macOS added, decision 2026-12-09-008 point 3).
- TC-008-3: help line for the rtl_verilator options.

All with negative check (old behaviour makes them fail), rows in
`docs/TEST_CHANGES.md`, board list, commit trailers.

## Decision 2026-12-09-008 (answered by Henry)

- 1A with conditions: Verilator runtime as Artistic-2.0; `mspice-rtl` is
  never passed on. `THIRD_PARTY.md` column "Used as" says "not shipped" in every row.
- 2A: `$finish` is `EMU026` (rd.md edge case changed).
- 3A, macOS `planned` too: `available` on Linux only (target list,
  `#[cfg(target_os = "linux")]`, tests, R8, C17, TC-008-2).
- 4A: Verilator in the shared CI job `emulators`.
- 5A: all output events at `t_e` before `stopped` (rd.md edge case changed).
- 6B: id `rtl_verilator` everywhere (list, CLI, wire, docs); the endpoint's
  `-` to `_` mapping is gone.

## Open

- CI job `emulators` (Henry commits it to `.github/`).
- Before merge: remove the test symlinks in `downloads/` of this worktree
  (avr, simavr, esp32, renode, arm-none-eabi, stm32, examples/*).
- 2026-12-09: CI job `emulators` (runs 48306518784, 48311457531): FETCH005,
  `FlexLexer.h: No such file or directory`. The runner has `flex` without
  `libfl-dev`. Line for Henry's job "System packages": add `libfl-dev`.
  `fetch-verilator.sh` now prints the last 40 lines of `build.log` on
  FETCH005 and names `libfl-dev` in "Needs".
