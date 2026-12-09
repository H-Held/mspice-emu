# RTL target: licence route, $finish, EMU002, CI step, same-time edges, wire id

- Ticket: 008
- Asked: 2026-12-09, DennisPockrandt
- Status: closed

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

Henry, 2026-12-09: delegated the choice to his AI ("nimm einfach das beste")
after discussing every point; recorded as his answer. The licence part is a
technical check of the licence texts, not legal advice.

- 2026-12-09, Henry, point 1: **1A, with the conditions below.**
  - Verilator (README, SPDX headers): `LGPL-3.0-only OR Artistic-2.0`.
    emu uses the Artistic-2.0 option for the runtime (`include/verilated*.cpp`).
    The LGPL-3.0 route is not taken: combined with the `GPL-2.0-or-later`
    driver, a distributed `mspice-rtl` could only be passed on under GPL-3.0
    terms. The FSF lists Artistic-2.0 as GPL-compatible; for `GPL-2.0-only`
    this is not relied on, `fpga/` is `GPL-2.0-or-later`.
  - Unmodified LGPL or Artistic code also brings duties when it is passed on
    (licence text, source or how to get it). The Verilator FAQ covers only
    changed Verilator code; it does not free unmodified copies from these
    duties. The FAQ says the user's own design and C++ code keep their own
    licence ("like GCC"). It says nothing explicit about the generated model
    code; that stays `verify` in `THIRD_PARTY.md`.
  - Condition: `mspice-rtl` is built per design on the user's machine and is
    never committed, uploaded or put into an installer by this project. As
    long as nothing is passed on, no distribution duties arise for it. If that
    changes, this decision must be opened again.
  - Licence and link matrix (to be copied into the installer ticket):

    | Artefact | Licence (as recorded) | How it is combined | Duty if the project passes it on |
    |---|---|---|---|
    | Verilator program (`bin/verilator`) | LGPL-3.0-only OR Artistic-2.0 | separate tool, built locally by `scripts/fetch-verilator.sh` | licence text; source or a way to get it; changes published |
    | Verilator runtime `include/verilated*.cpp` | same, used as Artistic-2.0 | compiled into `mspice-rtl` on the user's machine | as above, when the sources are shipped |
    | `fpga/driver.cpp` | GPL-2.0-or-later | compiled into `mspice-rtl` | GPL text and source (it is in this repository) |
    | `mspice-rtl` | combination of the two rows above plus the user's model | built per design, never passed on | none while never passed on |
    | QEMU (Espressif fork) plus `qemu/` patches | GPL-2.0, some files GPL-2.0-only | separate child process | GPL-2.0 text and the complete source including the patches |
    | `mspice-emu-simavr` | simavr 1.7 `sim/*.c` GPL-3.0-or-later (header scan 2026-12-08), `fifo_declare.h` LGPL-2.1-or-later; `simavr/bridge.c` GPL-2.0-or-later | statically linked into one program | only under GPL-3.0 terms: GPL-3.0 text and the complete source of that program |
    | mspice-emu itself | GPL-2.0-or-later | own program; MSpice talks to it over a socket | GPL text and source |

  - This merge does **not** settle the open question in MSpice
    `docs/OPEN_QUESTIONS.md` ("may GPL parts and Commons Clause parts ship
    together"). It must be settled before the first installer release that
    contains GPL components next to MSpice or Studio (Apache-2.0 with Commons
    Clause).
  - `THIRD_PARTY.md`: the column "where it is used" must say per row whether
    it is only fetched and built locally or shipped. Today everything is
    fetched; the "never shipped" note for Verilator stays true for emu#008.
    The installer ticket updates these rows when it ships anything.
- 2026-12-09, Henry, point 2: **2A** for emu#008 (`EMU026`, close without
  `bye`, as `EMU012`). Every run-ending emulator error gets the same follow-up:
  emu#010 sends it as `bye` with the MSpice#043 code. emu#010 now names
  `EMU012` (AVR and STM32) and `EMU026` (RTL) explicitly. The edge case line
  in emu#008 ("`bye` reason `design finished`") changes to `EMU026`.
- 2026-12-09, Henry, point 3: **3A, and macOS is `planned` too (differs).**
  `rtl_verilator` is `available` only on Linux. On Windows and macOS it is
  `planned` with `EMU002`. Reason: macOS is not tested in CI with Verilator,
  so the target must not claim to work there. `EMU002` tests then run on
  Windows and macOS in the `test` matrix. R8 and TC-008-2 change accordingly.
- 2026-12-09, Henry, point 4: **4A**, in the shared job `emulators`
  (2026-12-09-006 point 4), with `actions/cache` for the Verilator install.
- 2026-12-09, Henry, point 5: **5A.** DRAFT section 7 ("Early stop") requires
  every output event at `t_e` before `stopped`, so 5B would break the draft.
  It also avoids false intermediate states in the analog solver (two gates
  switched by one clock edge). Order within one time: pins file. The ticket
  line "one per call" is obsolete.
- 2026-12-09, Henry, point 6: **6B.** The target is `rtl_verilator`
  everywhere (CLI, list, wire, pinmap, docs, emu#007 planned entry, eval C1,
  C2, C17). All other target ids already have no `-`.
