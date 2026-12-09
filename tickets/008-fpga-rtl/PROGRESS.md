# 008 - Progress

Updated: 2026-12-09

## State

Code, tests and docs done on `ticket/008-fpga-rtl` (based on `dev` with
`ticket/007-stm32-renode` merged in: line protocol helper, target list with
the planned `rtl-verilator`). Merge waits for decision 2026-12-09-008
(licence route R7, CI step, `$finish`, `EMU002`, same-time edges, wire id)
and for the 006 and 007 merges.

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
- Target id on the wire: the draft allows only `a`-`z`, `0`-`9`, `_` in
  target ids, so the endpoint sends `rtl_verilator` for the list id
  `rtl-verilator` (`bridge/src/protocol/endpoint.rs` `wire_id`; no other
  id has a `-`). Decision point 6.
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
| C17 | pass (Linux part): without Verilator the RTL tests fail with the `EMU008` text (seen before the build); Windows part: test `rtl_verilator_is_planned_on_windows`, compiled for `x86_64-pc-windows-gnu`, not run |
| C18 | pass: `two_runs_give_identical_event_lists` |
| C19 | pass: driver adding wall-clock ns to edge times: `two_runs_give_identical_event_lists` fails |
| C20 | pass: inout case in `unknown_wide_and_inout_ports_are_emu023_emu024` |

## Test changes

- TC-008-1: `bridge/tests/target.rs` `StartOptions` literal gets
  `..StartOptions::default()` (new fields).
- TC-008-2: rtl-verilator available except on Windows; `EMU002` checks
  only on Windows, Linux checks `EMU006 needs '--design <file>'`.
- TC-008-3: help line for the rtl-verilator options.

All with negative check (old behaviour makes them fail), rows in
`docs/TEST_CHANGES.md`, board list, commit trailers.

## Deviations from the ticket (decision 2026-12-09-008)

- `$finish`: `EMU026` error instead of a `bye` reason `design finished`
  (not in the draft).
- `advance` to the current time: `P0010` (as 2026-12-09-006 point 3), not
  "allowed, no clock edge runs".
- Same-time edges: all output edges of one clock edge in one `advance`.
- Wire id `rtl_verilator`.

## Open

- Decision 2026-12-09-008; CI step (point 4).
- Before merge: remove the test symlinks in `downloads/` of this worktree
  (avr, simavr, esp32, renode, arm-none-eabi, stm32, examples/*).
