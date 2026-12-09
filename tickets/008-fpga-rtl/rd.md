# 008 - E7 FPGA / RTL target with Verilator

- Status: in-progress
- Difficulty: hard (external compiler flow, generated C++ with runtime library, licence choice, time from RTL clock)
- Task: E7
- Requested by: Henry
- Locked by: DennisPockrandt
- Base: dev
- Branch: ticket/008-fpga-rtl
- Merge into: dev
- Needs: emu#004 (protocol endpoint and child helper merged on dev), emu#002 (hygiene check and `scripts/fetch.sh` merged on dev)
- Related: MSpice SIL-01, emu#005
- Decision: none
- Version impact: Y

## Goal

Simulate an FPGA design as a digital block next to the analog circuit. The
user gives portable Verilog (RTL) and a pin file. Verilator builds a model.
Pins are the same `edge` events as for microcontrollers. No vendor tool,
vendor IP or bitstream is used. This is RTL simulation, not a model of one
FPGA chip.

## Requirements

- R1: New target `rtl_verilator` (name `RTL design`, emulator `Verilator`) in
  the target list. `available` only when `verilator` is found. `mspice-emu
  serve --target rtl_verilator --design <top.v> --pins <file.pins>
  --clock-hz <n>` builds the model (cache in `downloads/rtl-cache/`) and runs
  it as its own child program `fpga/` (emu#004 helper).
- R2 (pins file): text lines `in <port>`, `out <port>`, `clock <port>`;
  `#` starts a comment. Only 1-bit ports are pins. Unknown port: `error
  EMU023: design has no port '<name>'`. Wider port: `error EMU024: port
  '<name>' is <n> bits wide; only 1-bit ports are pins`. Bad line: `error
  EMU024`-free text `error EMU006: <file>:<line>: <reason>`.
- R3 (time): the adapter drives the clock pin. Half period is
  `1000000000000 / (2 x clock-hz)` ps, only if that is an integer, else
  `error EMU006: clock-hz <n> gives a half period that is not a whole number
  of ps`. Model time and protocol time are the same integer ps. Output edges
  carry the time of the clock edge that caused them (zero-delay RTL).
- R4 (events): example `examples/rtl/blink.v` (own source, SPDX header): a
  counter toggles `led` every 1000 clock cycles. With `--clock-hz 50000000`
  (half period 10000 ps): `led` edges at n x 20000000 ps exactly (0 ps
  tolerance). An `in` pin driven by the engine (`edge` from MSpice) is
  applied at the next clock edge at or after its time. `advance` stops at the
  first output edge.
- R5 (build): `scripts/fetch-verilator.sh` fetches a pinned Verilator
  source release with `scripts/fetch.sh` (SHA-256) and builds it into
  `downloads/`. A C++ compiler is a documented prerequisite, not fetched.
  Build failure of the design: `error EMU025: design build failed: <first
  line of Verilator output>`. Verilator missing: `EMU008` (emu#004) with
  `needs 'verilator'`.
- R6 (no vendor): only portable RTL. A design instantiating a vendor
  primitive (for example `BUFG`) fails with `EMU025` and the first Verilator
  line names the module. No vendor library (Xilinx unisims, Intel altera_mf,
  Lattice cells) or encrypted/bitstream file is shipped or fetched. The
  forbidden extensions of emu#002 (`.dcp .xci .ngc .bit .sof .pof .qxp .vp`)
  and directories `unisims`, `altera_mf` stay rejected.
- R7 (licence): `fpga/` is licensed `GPL-2.0-or-later`. The Verilator runtime
  is used under its `Artistic-2.0` option, not LGPL-3.0, so no GPL-2.0-only
  conflict arises `(assumed, verify)`. `THIRD_PARTY.md` row for Verilator
  (`LGPL-3.0-only OR Artistic-2.0`, `verify`) and a line that Icarus Verilog
  (GPL-2.0-or-later, `verify`) is a possible second adapter, not used here.
  The generated model code belongs to the design owner (`verify` in Verilator
  docs). `mspice-emu-hygiene check .` passes.
- R8: Linux only: the target is `available` on Linux. On Windows and macOS
  it is `planned` with `error EMU002` text, not an error crash (decision
  [2026-12-09-008](../../decisions/closed/2026-12-09-008-rtl-licence-ci-finish.md)
  point 3: macOS is not tested in CI with Verilator; Windows: emu#019). Tests: `speed_medium` or
  `speed_slow`, missing Verilator is a failed test, not a skip.
- R9: Determinism: two runs give identical event lists.

## Edge cases and errors

- Design with `$display`/`$finish`: output goes to the log, `$finish` ends the
  run with `error EMU026` (run stops, connection closed without `bye`, as
  `EMU012`; decision 2026-12-09-008 point 2). emu#010 later sends it as `bye`
  with the MSpice#043 code.
- X or Z values do not exist (Verilator is 2-state). Tri-state pins are out of
  scope. A design with `inout` port named in the pins file: `EMU024` text
  `port '<name>' is inout; only 1-bit in and out ports are pins`.
- `advance` to the current time (`until` = `t_acc`): `P0010`, as DRAFT.md
  section 7 (decision 2026-12-09-006 point 3).
- Same-time events: every output event at `t_e` comes before `stopped`, in
  port order of the pins file (DRAFT.md section 7, decision 2026-12-09-008
  point 5).

## Affected areas

- `fpga/` (new folder: driver, build helper), `bridge/src/target.rs`,
  `examples/rtl/`, `scripts/fetch-verilator.*`, `THIRD_PARTY.md`,
  `README.md` (layout row), `docs/PLAN.md`, `CHANGELOG.md`.

## Out of scope

- Icarus Verilog adapter (event-driven, 4-state, later ticket). VHDL (GHDL).
- Timing-accurate or gate-level simulation of a real FPGA, place and route,
  vendor tools, bitstreams. Analog behaviour of FPGA pins (levels, drive
  strength): the circuit side models the pad.
- Multi-bit buses. Several clocks.

## Decisions and assumptions

- 2026-12-03: Verilator first: fast, cycle-based, exact ps from the clock.
  Icarus is slower but needs no C++ compile and has 4-state values. Henry
  chooses if both are wanted. (assumed)
- 2026-12-03: needs Henry's check before merge: `fpga/` licence and the
  Verilator Artistic-2.0 route. If unsure, the worker writes a file in
  `decisions/open/` and continues with everything else.
- 2026-12-03: code names `EMU023` to `EMU026` reserved for this ticket.
