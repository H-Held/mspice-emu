# 002 - Licence hygiene check and pinned downloads

- Status: in-progress
- Difficulty: medium (many small rules, std only, fixtures built at test time, no hardware)
- Task: EMU-05
- Requested by: Henry
- Locked by: DennisPockrandt
- Base: dev
- Branch: ticket/002-licence-hygiene
- Merge into: dev
- Needs: none
- Related: emu#005, emu#006, emu#007, emu#008
- Decision: none
- Version impact: Z

## Goal

Machine check that keeps vendor SDKs, ROMs, blobs, unclear licences and GPL
mixing out of the repository. One shared download helper with SHA-256 pin, so
target tickets download and never commit. Runs in the normal `cargo test`, so
CI needs no change.

## Requirements

Binary `mspice-emu-hygiene` in new crate `tools/hygiene` (std only,
GPL-2.0-or-later). Findings go to stderr as `error HYGnnn: <path>: <text>`,
sorted by path, all of them. Exit 0 clean, 1 findings, 2 usage. Paths are
relative to the scanned directory, with `/`. `.git/`, `target/`, `downloads/`
are skipped. Non-UTF-8 files never panic.

- R1: `mspice-emu-hygiene check <dir>`: clean: stdout `hygiene: ok (N files)`,
  exit 0. Missing command or directory: `error HYG000: ...`, exit 2, stdout
  empty. Texts: `missing command; see 'mspice-emu-hygiene --help'`,
  `directory '<dir>' not found`.
- R2 (HYG001): file extension in `bin rom elf hex a o obj lib dll so dylib exe
  img fw zip tar gz xz bz2 7z jar dcp xci ngc bit sof pof qxp vp` (last 8: FPGA
  vendor binary or encrypted formats, list to verify), or a NUL byte in the
  first 8192 bytes: `<path>: binary or archive file type '.<ext>' is not
  allowed; download it with scripts/fetch.sh instead` and `<path>: binary
  content (NUL byte) is not allowed; download it with scripts/fetch.sh
  instead`.
- R3 (HYG002): file over 1048576 bytes: `<path>: file is <n> bytes, limit is
  1048576`.
- R4 (HYG003): text file (not `*.md`, not `LICENSE*`, not
  `tools/hygiene/markers.txt`) contains a marker from `markers.txt`
  (case-insensitive: `SLA0044`, `Ultimate Liberty`, `Proprietary and
  Confidential`): `<path>:<line>: forbidden licence marker '<marker>'`.
- R5 (HYG004): a path component equals `esp-idf`, `CMSIS`, `avr-libc`,
  `unisims`, `altera_mf`, starts with `STM32Cube`, or ends with `_HAL_Driver`
  (case-insensitive): `<path>: vendor SDK directory '<name>' is not allowed;
  build against a downloaded copy`.
- R6 (HYG005): source files (`rs c h cpp hpp py sh ps1 v sv repl cs`) have
  `SPDX-License-Identifier:` in the first 10 lines. Allowed value per folder:
  `simavr/` `GPL-3.0-or-later`; `qemu/` `GPL-2.0-or-later` or `GPL-2.0-only`
  (patches may touch GPL-2.0-only files, `(assumed)`); everything else
  `GPL-2.0-or-later`. Texts: `<path>: missing SPDX-License-Identifier in first
  10 lines` and `<path>: licence '<found>' not allowed in this folder, expected
  '<expected>'`. `.patch` files are not checked.
- R7 (HYG006): GPL separation. Outside `simavr/`: no line with `#include
  "sim_`, `#include <simavr/`, and no `simavr` dependency in a `Cargo.toml`:
  `<path>:<line>: simavr (GPL-3.0) code must stay in simavr/`. Inside
  `simavr/`: no `#include "hw/` or `#include "qemu/`: `<path>:<line>: simavr/
  must not use QEMU code`.
- R8: `scripts/fetch.sh <url> <sha256> <dest>` (POSIX sh, `curl`, `sha256sum`
  or `shasum -a 256`) and `scripts/fetch.ps1` with the same arguments. `dest`
  must be inside `downloads/` (in `.gitignore`). Right hash already present:
  prints `fetch: <dest> already present`, no download. Errors, all to stderr:
  `error FETCH000: usage: fetch.sh <url> <sha256> <dest>` (exit 2),
  `error FETCH000: sha256 must be 64 lowercase hex digits` (exit 2),
  `error FETCH001: sha256 mismatch for <dest>: expected <e>, got <g>` (exit 1,
  `<dest>` deleted), `error FETCH002: download failed for <url>` (exit 1),
  `error FETCH003: destination must be inside downloads/` (exit 1, also for
  `..`).
- R9 (HYG008): in `scripts/` (not `fetch.*`) a line with `curl`, `wget` or
  `Invoke-WebRequest`: `<path>:<line>: direct download; use scripts/fetch.sh
  with a pinned SHA-256`.
- R10 (HYG007, HYG009): checked only if `<dir>/THIRD_PARTY.md` exists. It gets a second table "External
  programs (not part of this repository)" with columns `Program | Version |
  Licence | Used as | Obtained by`. Rows for QEMU (Espressif fork), simavr,
  Renode, Verilator from the licence table in `docs/PLAN.md`; uncertain
  licences keep the word `verify`. An empty cell: `THIRD_PARTY.md:<line>:
  external program row has empty column '<name>'` (HYG009). Missing table:
  `THIRD_PARTY.md: table 'External programs' not found` (HYG007).
- R11: Exceptions only in `<dir>/.hygiene-allow`, one line `<path> <reason>`,
  for HYG001 and HYG002 only. HYG003 to HYG006 are never allowed. Every entry
  needs Henry's decision (header comment says so). Bad line:
  `error HYG000: .hygiene-allow:<line>: entry needs a path and a reason`,
  exit 2.
- R12: Integration test `tools/hygiene/tests/repo.rs` runs `check` on the
  repository root, so `cargo test --workspace` enforces it. The current
  repository passes.

## Edge cases and errors

- Empty directory: `hygiene: ok (0 files)`.
- Symlinks are not followed. A symlink counts as a file by its own name.
- Several findings in one file: one line each, line order.
- A finding in an allowlisted file with HYG003 is still reported.

## Affected areas

- `Cargo.toml`, `Cargo.lock`, `tools/hygiene/` (new), `scripts/fetch.sh`,
  `scripts/fetch.ps1`, `.gitignore`, `THIRD_PARTY.md`, `docs/PLAN.md`
  (licence table, only if wrong), `CHANGELOG.md`, `README.md` (layout row).

## Out of scope

- `.github/`, `deny.toml`, `AGENTS.md` (protected). No CI change needed.
- Scanning git history. Checking crate licences (`cargo deny` does it).
- Legal advice. Table entries marked `verify` need a human check.

## Decisions and assumptions

- 2026-12-03: runs as `cargo test`, not as new CI step, because `.github/` is
  protected and the existing CI already runs all tests on three systems. (assumed)
- 2026-12-03: 1 MiB limit and the extension list are first values. Changing
  them later is a normal ticket change. (assumed)
- 2026-12-03: `qemu/` allows `GPL-2.0-only` for files taken from QEMU. New
  files should still use `GPL-2.0-or-later`. (assumed, verify per QEMU file)
- 2026-12-03: no `.hygiene-allow` entry exists at merge. Even redistributable
  ROMs (esp-rom-elfs, Apache-2.0 per PLAN, verify) are downloaded, because
  Apache-2.0 data inside a GPL-2.0-only context is unclear.
