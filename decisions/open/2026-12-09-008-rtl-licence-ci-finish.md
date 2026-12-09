# RTL target: licence route, $finish, EMU002, CI step, same-time edges, wire id

- Ticket: 008
- Asked: 2026-12-09, DennisPockrandt
- Status: open

## Question

1. Licence (R7, ticket asks for Henry's check before merge): `fpga/` is
   `GPL-2.0-or-later` (own `driver.cpp`). The per-design program
   `mspice-rtl` compiles the Verilator runtime (`include/verilated*.cpp`,
   `LGPL-3.0-only OR Artistic-2.0`) in and is used under the Artistic-2.0
   option. The program is built on the user's machine into
   `downloads/rtl-cache/` and never committed or shipped. Generated model
   code belongs to the design owner (Verilator docs, `verify`). OK?
2. `$finish` (edge case, assumed "bye reason `design finished`"): the draft
   has no such `bye` reason (only `done` and errors). Built: the run stops
   with `error EMU026: design called $finish at <t> ps`, connection closed
   without `bye`, as for `EMU012`/`EMU021`. `$display` goes to the `serve`
   stderr.
3. With emu#008 `rtl-verilator` is available on Linux and macOS, `planned`
   only on Windows (R8). So `EMU002` is reachable only on Windows; the
   `EMU002` tests run there only (TC-008-2). On Linux the tests check
   `EMU006 target 'rtl-verilator' needs '--design <file>'` instead.
4. CI: the RTL tests (module `speed_medium` in `cli/tests/rtl.rs`, Linux)
   need `sh scripts/fetch-verilator.sh` (source 5.054, built with the
   system C++ compiler, autoconf, flex, bison, perl, python3; about 5 min on
   12 cores). Without it they fail by design (R8). Same question as
   2026-12-09-006 point 4 and 2026-12-09-007 point 1.
5. Edge case "same-time events: one per call, in port order of the pins
   file". Built: one `advance` stops after the clock edge that changed
   outputs and returns all output edges of that clock edge (pins-file
   order), then `stopped event` at that time. Read as "one call per clock
   edge". OK, or one edge per `advance` call?
6. Target id: the ticket names the target `rtl-verilator`, but the draft
   allows only `a`-`z`, `0`-`9` and `_` in `targets[].id` (`hello` of an
   id with `-` is rejected by the client). Built: `list-targets` and
   `--target` use `rtl-verilator`, the endpoint sends `rtl_verilator`
   (`-` becomes `_`); `pinmap` uses `rtl_verilator`.

## Why it matters

1. Licence of the built program; the ticket makes it a merge condition.
2. Error codes and `bye` reasons are public; MSpice may match on them.
3. `EMU002` is public; on Linux CI it is no longer tested.
4. Without the CI step the Linux job on `dev` turns red after the merge.
5. Engine side has to handle several edges with one time.
6. MSpice project files store the wire id; two spellings may confuse.

## Options

| Option | Consequences |
|---|---|
| 1A: Artistic-2.0 route, `fpga/` GPL-2.0-or-later (as built) | as ticket R7; `verify` stays in `THIRD_PARTY.md` |
| 1B: LGPL-3.0 route | built program effectively GPL-3.0; `fpga/` would need GPL-3.0-or-later compatible terms |
| 2A: `EMU026` error (as built) | no draft change; run ends as an error |
| 2B: new draft `bye` reason `design finished` | MSpice draft change (MSpice ticket); emu sends `bye` and exits 0 |
| 3A: `EMU002` tested on Windows only (as built) | no fake target |
| 3B: list `rtl-icarus` (Icarus Verilog, ticket "out of scope") as planned | `EMU002` tested everywhere; target list shows a target nobody builds yet |
| 4A: Verilator step in the same emulator job as 006/007 | one job; cache `downloads/verilator/install`, key from `scripts/fetch-verilator.sh` |
| 4B: own job `rtl` (Linux) | independent; one more job |
| 5A: all edges of one clock edge per `advance` (as built) | fewer round trips; same as AVR/QEMU when several pins change in one step |
| 5B: one edge per `advance` | driver keeps the rest for the next call |
| 6A: list id `rtl-verilator`, wire id `rtl_verilator` (as built) | ticket texts stay; two spellings |
| 6B: rename the target to `rtl_verilator` everywhere | one spelling; ticket and eval texts change (C1, C2, C17), `scripts/fetch-verilator.sh` hint unchanged |
| 6C: MSpice draft allows `-` in target ids | MSpice ticket; emu needs no mapping |

Step for 4A or 4B (Ubuntu runner):

```yaml
      - name: RTL build (Verilator)
        if: runner.os == 'Linux' && hashFiles('scripts/fetch-verilator.sh') != ''
        run: |
          sudo apt-get install -y autoconf flex bison help2man
          sh scripts/fetch-verilator.sh
```

## Recommendation

1A, 2A, 3A, 4A, 5A, 6B (one spelling; small change before anything uses the id).

## Blocked

Merge of emu#008 into `dev` (points 1, 4 and 6). emu#008 builds on
`ticket/007-stm32-renode` (merged in for the line protocol helper and the
target list), so it also waits for the 006 and 007 merges.

## Can continue

eda#001. emu#008 code and tests are done on `ticket/008-fpga-rtl`.
`advance` to `t_acc` follows 2026-12-09-006 point 3 (built as there:
`P0010`); the ticket's "allowed, no clock edge runs" changes with it.

## Answer

Only Henry's explicit answer, with date. Filled in by Henry's AI.
