# 008 - E7 FPGA / RTL target with Verilator - Eval

## Setup

Linux or WSL, C++ compiler, Rust 1.100.0. Nothing external is committed. From
the repo root:

```sh
sh scripts/fetch-verilator.sh        # pinned Verilator source, built into downloads/
cargo build --release --locked
```

Fixtures (bad designs, pin files) are written to a temp directory `$T` at check
time. Without Verilator the checks that need it are `failed`, not skipped.
Test client: helper from emu#004.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `mspice-emu list-targets`; `serve --target rtl_verilator --design examples/rtl/blink.v --pins examples/rtl/blink.pins --clock-hz 50000000 --listen tcp:127.0.0.1:0`, `hello`, `bye` | `rtl_verilator` is `available`; handshake ok; no child process after `bye` |
| C2 | R1 | negative | start without Verilator | `error EMU008: target 'rtl_verilator' needs 'verilator'; run scripts/fetch-verilator.sh`, exit 1, stdout empty |
| C3 | R2 | positive | pins file with comments and `in`, `out`, `clock` lines | accepted |
| C4 | R2 | negative | pins naming `nosuch`; a 8-bit port; a line `foo` | `error EMU023: design has no port 'nosuch'`; `error EMU024: port 'data' is 8 bits wide; only 1-bit ports are pins`; `error EMU006: <file>:<line>: <reason>`; exit 1 (2 for the last), stdout empty |
| C5 | R3 | positive | `--clock-hz 50000000`; `--clock-hz 100000000` | half periods 10000 ps and 5000 ps |
| C6 | R3 | negative | `--clock-hz 12000000` (half period 41666.67 ps) | `error EMU006: clock-hz 12000000 gives a half period that is not a whole number of ps`, exit 2 |
| C7 | R4 | positive | run `blink` for 100000000 ps | `edge` on `led` at 20000000, 40000000, 60000000, 80000000, 100000000 ps, exact; levels alternate |
| C8 | R4 | negative | `advance` to 10000000 ps, then lower; engine `edge` on an `in` pin before the current time | no edge before 20000000, `stopped` at exactly 10000000; lower time: draft error, state unchanged |
| C9 | R4 | positive | `in` pin driven at 15000 ps in `examples/rtl/echo.v` (out = in, registered) | `out` edge at the next clock edge at or after 15000 ps (20000 ps for a 10000 ps half period), exact |
| C10 | R5 | positive | `sh scripts/fetch-verilator.sh` twice | second run prints `fetch: <dest> already present` |
| C11 | R5 | negative | design with a syntax error; `sh scripts/fetch.sh <verilator-url> <wrong-sha256> downloads/v.tar.gz` | `error EMU025: design build failed: <first Verilator line>`, exit 1; `error FETCH001: sha256 mismatch for downloads/v.tar.gz: expected ..., got ...`, file removed |
| C12 | R6 | positive | `mspice-emu-hygiene check .` | exit 0; no vendor file in the tree |
| C13 | R6 | negative | design instantiating `BUFG`; temp copy with `x.dcp` and `unisims/a.v` | `error EMU025: design build failed: ...` with `BUFG` in the text, exit 1; hygiene: `error HYG001: x.dcp: binary or archive file type '.dcp' is not allowed; download it with scripts/fetch.sh instead` and `error HYG004: unisims/a.v: vendor SDK directory 'unisims' is not allowed; build against a downloaded copy` |
| C14 | R7 | positive | read `THIRD_PARTY.md`, `fpga/` headers | Verilator row with `verify`; Icarus noted as not used; all `fpga/` source files `GPL-2.0-or-later` |
| C15 | R7 | negative | temp copy: `fpga/x.cpp` with `GPL-3.0-or-later` | `error HYG005: fpga/x.cpp: licence 'GPL-3.0-or-later' not allowed in this folder, expected 'GPL-2.0-or-later'` |
| C16 | R8 | positive | `cargo test --workspace --release --locked` on Linux | pass, RTL tests in `speed_medium`/`speed_slow` |
| C17 | R8 | negative | RTL test group without Verilator; on Windows and macOS: `serve --target rtl_verilator ...` | tests fail (not skipped) with `EMU008` text; Windows and macOS: `error EMU002: target 'rtl_verilator' is planned and cannot be started yet`, exit 1 |
| C18 | R9 | positive | run `blink` twice, diff event lists | byte-identical |
| C19 | R9 | negative | temp copy: let the driver add wall-clock time to an event | diff fails |
| C20 | R2 | negative | pins file naming an `inout` port | `error EMU024: port '<name>' is inout; only 1-bit in and out ports are pins` |

## Required tests

- all, with Verilator present

## Done when

- All checks and required tests pass. Henry has seen the licence points in R7
  (or `decisions/open/` holds the question).
