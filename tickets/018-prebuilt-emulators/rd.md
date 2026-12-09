# 018 - Prebuilt emulator package for the installer

- Status: draft
- Difficulty: hard (four external programs, two platforms, licence duties when shipping)
- Task: none
- Requested by: Henry
- Locked by: none
- Base: dev
- Branch: ticket/018-prebuilt-emulators
- Merge into: dev
- Needs: emu#006, emu#007, emu#008 merged
- Related: emu#019 (RTL on Windows), MSpice main installer (own ticket, not yet written), eda#006
- Decision: [2026-12-09-008-rtl-licence-ci-finish](../../decisions/closed/2026-12-09-008-rtl-licence-ci-finish.md) point 1 (licence and link matrix)
- Version impact: Y

## Goal

The project is public and meant for everybody. A user must not build QEMU,
simavr, Renode or Verilator from source or run a `fetch` script. emu provides
a ready package per platform that the main installer offers as the optional
part "emu" (by checkbox). Only `mspice-rtl` is still built on the user's
machine, automatically by `mspice-emu serve`, because it depends on the user's
design.

## Requirements

- R1: A script `scripts/package.sh` (Linux x64) and `scripts/package.ps1`
  (Windows x64) builds one archive per platform:
  `mspice-emu-<version>-<platform>.zip` with `mspice-emu`, the QEMU build
  (Linux; Windows only if it builds), `mspice-emu-simavr` (Linux), Renode
  portable, and on Linux Verilator with its runtime sources. Pinned versions
  and SHA-256 as in `THIRD_PARTY.md`.
- R2: With the unpacked archive and no network, every target that is
  `available` on that platform passes its `speed_medium` example run
  (blink or adc). No `fetch` script, no compiler except the C++ compiler
  that `rtl_verilator` needs on Linux (documented system requirement).
- R3: Licence duties for every shipped part, per the matrix in decision
  2026-12-09-008 point 1: licence texts in `licenses/` inside the archive;
  complete corresponding source (including the patches in `qemu/` and
  `simavr/bridge.c`) as a second archive `mspice-emu-<version>-source.zip`
  next to it, and a written offer in `licenses/SOURCE.md`. `mspice-emu-simavr`
  is shipped under GPL-3.0 terms.
- R4: `THIRD_PARTY.md` gets a column "shipped" (yes/no) per row. Rows that
  the package ships say so; the Verilator "never shipped" note then refers
  only to `mspice-rtl`.
- R5: `mspice-rtl` is never part of the package or of the source archive.
- R6: The package has a version and SHA-256 per file, so the main installer
  can check it (PRODUCT_PLAN "Installer").

## Edge cases and errors

- Package started without the C++ compiler that `rtl_verilator` needs:
  `rtl_verilator` is not `available`; `list-targets` says why, other targets
  work.
- Archive damaged (SHA-256 mismatch): the check script names the file and
  stops.

## Affected areas

- `scripts/`, `THIRD_PARTY.md`, `docs/`, `CHANGELOG.md`; CI job that builds the
  package on release tags (CI is Henry's file: deliver the YAML).

## Out of scope

- The main installer itself (MSpice repository, own ticket).
- RTL on Windows (emu#019).
- macOS package (RTL `planned` there; other targets: later ticket).
- The legal question "GPL parts next to Commons Clause parts in one
  installer" (MSpice `docs/OPEN_QUESTIONS.md`): must be settled before the
  first release; this ticket only builds the emu package.

## Decisions and assumptions

- 2026-12-09: Henry: users must not build emulators themselves when the
  project is public; ship them prebuilt with licence texts and source offer.
