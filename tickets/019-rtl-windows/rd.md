# 019 - RTL on Windows without own build: evaluate two routes

- Status: blocked
- Difficulty: medium (two prototypes, measurement, licence check; no product code)
- Task: none
- Requested by: Henry
- Locked by: none
- Base: dev
- Branch: ticket/019-rtl-windows
- Merge into: dev
- Needs: emu#008 merged
- Related: emu#018 (prebuilt package), emu#008 R8 (`rtl_verilator` is `planned` on Windows and macOS)
- Decision: [2026-12-09-008-rtl-licence-ci-finish](../../decisions/closed/2026-12-09-008-rtl-licence-ci-finish.md) points 1 and 3
- Version impact: none

## Goal

Windows users get RTL simulation from the installer, without WSL, MSYS2 or a
compiler they install themselves. Today `rtl_verilator` is `planned` on
Windows. This ticket finds the better route and asks Henry to choose; the
implementation is a later ticket.

## Requirements

- R1: Route A, Verilator with a bundled compiler: prototype on Windows x64
  with Verilator built for Windows (MinGW-w64) and a C++ compiler that may be
  shipped. Two variants: A1 MinGW-w64 GCC (WinLibs build, GPL-3.0 with GCC
  Runtime Library Exception), A2 LLVM-MinGW (Apache-2.0 with LLVM
  exception). Verilator's `bin/verilator` is a Perl script: the prototype
  calls `verilator_bin.exe` directly with `VERILATOR_ROOT`, or records which
  Perl it needs. `make` is replaced by a direct compiler call or a bundled
  `mingw32-make`. `examples/rtl/blink.v` runs through `fpga/driver.cpp` and
  gives the edges of emu#008 R4.
- R2: Route B, Icarus Verilog as a second adapter (event-driven, no per-design
  C++ build): prototype with the same `blink.v` and pins file, same edges.
  The bridge to emu is a VPI module (C, built once, shipped). Icarus is
  4-state: the prototype records what happens with X and Z on an `out` pin
  (proposal: `EMU0xx` error, no guessing a level).
- R3: For both routes the decision file records: added installer size, first
  run time (including build) and repeat run time of `blink.v` for 1 s of
  simulated time at `--clock-hz 50000000` (the Linux Verilator time of
  emu#008 as reference), licence of every shipped part and the duties when shipping
  (as the matrix in decision 2026-12-09-008 point 1), and what a user must
  install themselves (goal: nothing).
- R4: Result is a decision file in `decisions/open/` with options A, B and
  "both", and a recommendation. No product code on `dev`.

## Edge cases and errors

- A route that cannot run without a user installation: record it as failed
  with the reason; do not work around it with WSL.
- Windows machine: the GitHub `windows-2025` runner has compilers and MSYS2
  preinstalled, so it is not a fresh VM. The prototypes run on Dennis'
  Windows machine in a fresh Windows Sandbox (or VM); CI can only build.

## Affected areas

- `decisions/open/`, prototype notes in this ticket folder.

## Out of scope

- Implementation, installer, macOS.

## Decisions and assumptions

- 2026-12-09: Henry: the public project must work without self-built tools;
  Windows RTL is checked with a bundled compiler or Icarus Verilog.
- 2026-12-09: refined by Dennis: route A in two compiler variants, Perl and
  make of Verilator named, VPI bridge and 4-state rule for route B, fixed
  clock for the time measurement, test machine (fresh Windows Sandbox, not
  the CI runner).
