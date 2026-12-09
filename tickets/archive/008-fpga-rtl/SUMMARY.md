# 008 - Summary

- Result: done. Target `rtl_verilator` (Linux): Verilog design built with
  Verilator 5.054, driven by `fpga/driver.cpp` over the line protocol; clock
  from `--clock-hz`, pins file, output edges exact to the clock, build cache,
  EMU006, EMU008, EMU023 to EMU026. Windows and macOS: `planned`.
- Merged into: `dev`
- Version impact: Y
- Last complete progress: `PROGRESS.md` on the ticket branch (`cbaab80`),
  replaced by this summary.

## Result

- `scripts/fetch-verilator.sh`: Verilator source pinned, build into
  `downloads/verilator/install/`; flex 2.7 `yyread()` patch only when the
  system header declares it; prints the end of `build.log` on FETCH005.
- `bridge/src/rtl.rs`: options and pins file checked before Verilator is
  needed; two-pass build (`--cc` for the port list, then `--build` with the
  driver and a generated port table); cache in `downloads/rtl-cache/<key>/`.
- `fpga/driver.cpp` (GPL-2.0-or-later); examples `blink`, `echo`.

## Decisions

- 2026-12-09, decision
  [2026-12-09-008](../../../decisions/closed/2026-12-09-008-rtl-licence-ci-finish.md)
  (Henry): Verilator runtime as Artistic-2.0, `mspice-rtl` never passed on;
  `$finish` is EMU026; `available` on Linux only (macOS `planned` too);
  shared CI job `emulators`; all output events at `t_e` before `stopped`;
  id `rtl_verilator` everywhere.
- 2026-12-09: the CI runner needs `libfl-dev` (`FlexLexer.h`); Henry added
  it to the job (`926454e`). `fetch-verilator.sh` names it in "Needs".

## Rejected approaches

- Icarus Verilog (no cycle-exact C++ model, licence); `-` in target ids
  (the draft allows only `a`-`z`, `0`-`9`, `_`).

## Tests

| Command | Result |
|---|---|
| `cargo test --workspace --release --locked` (Linux, all emulators built) | 189 passed (rtl: 14 tests) |
| `cargo fmt --all --check`; clippy Linux and `--target x86_64-pc-windows-gnu` | pass |
| Negative: `<` instead of `<=` in the driver (C9); wall-clock time in edge times (C19); BUFG primitive (C13) | tests fail or EMU025 as expected |

CI run 48367329600 (`e857d78`, `dev` with libfl-dev merged in): all jobs
success, job `emulators` with the Verilator build on a cold cache.

Measured: blink at 50 MHz edges at exact multiples of 20000000 ps; input
takes effect at the next rising clock edge; `$finish` at 60000 ps gives
EMU026.

## Test changes

- TC-008-1: `StartOptions` literal gets `..StartOptions::default()`.
- TC-008-2: `rtl_verilator` available on Linux only; EMU002 on Windows and
  macOS.
- TC-008-3: help line for the `rtl_verilator` options.

## Open points

- 019: RTL on Windows without own build (needs a Windows machine).
- 010 needs MSpice#043.
