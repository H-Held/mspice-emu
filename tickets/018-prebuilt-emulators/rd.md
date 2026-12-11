# 018 - Prebuilt emulator package for the installer

- Status: in-progress
- Difficulty: hard (four external programs, two platforms, licence duties when shipping)
- Task: none
- Requested by: Henry
- Locked by: DennisPockrandt
- Base: dev
- Branch: ticket/018-prebuilt-emulators
- Merge into: dev
- Needs: emu#006, emu#007, emu#008 merged
- Related: emu#019 (RTL on Windows), MSpice#053 (main installer), eda#006, emu#020 (package also ships `examples/bin/esp32s3-demo.elf`, Henry 2026-12-09)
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
  `mspice-emu-<version>-<platform>.zip`. Contents:

  | Part | Linux x64 | Windows x64 |
  |---|---|---|
  | `mspice-emu` | yes | yes |
  | QEMU (Espressif fork with `qemu/` patches) | yes | cross-built with MinGW-w64 (R8) |
  | `mspice-emu-simavr` | yes | no (`atmega328p` not built on Windows, as today) |
  | Renode portable (with its .NET runtime) | yes | yes |
  | Verilator (program and `include/` runtime sources, no `*_dbg` binaries) | yes | no (emu#019) |
  | Example firmware of `examples/` (blink, adc) per target | yes | yes |

  Pinned versions and SHA-256 as in `THIRD_PARTY.md`. No compiler and no
  ESP-IDF in the package (they only build the examples).
- R2: With the unpacked archive and no network, every target that is
  `available` on that platform passes its `speed_medium` example run
  (blink or adc). Exception `esp32s3`: offline it runs only with
  `ESP32S3_ROM_PATH` (R10). No `fetch` script, no compiler except the C++ compiler
  that `rtl_verilator` needs on Linux (documented system requirement).
- R3: Licence duties for every shipped part, per the matrix in decision
  2026-12-09-008 point 1: licence texts in `licenses/` inside the archive;
  complete corresponding source (including the patches in `qemu/` and
  `simavr/bridge.c`) as a second archive `mspice-emu-<version>-source.zip`
  next to it, and a written offer in `licenses/SOURCE.md`. `mspice-emu-simavr`
  is shipped under GPL-3.0 terms.
- R4: `THIRD_PARTY.md`: the column "Used as" says per row "shipped in the
  package" or "not shipped: ..." (emu#008 added "not shipped" to every row;
  the hygiene check keeps 5 columns). Rows that the package ships say so;
  the Verilator note then refers only to `mspice-rtl`.
- R5: `mspice-rtl` is never part of the package or of the source archive.
- R6: The package has a version and SHA-256 per file (`manifest.json` in the
  archive root), so the main installer can check it (PRODUCT_PLAN
  "Installer", MSpice#053 R2).
- R7: Program lookup: `mspice-emu` finds every program relative to its own
  executable (`<exe dir>/emulators/...`, layout in `docs/`), and falls back
  to `downloads/` in the repository (development). Today the paths are fixed
  relative to the working directory (`downloads/...`); a package started
  from any directory must work.
- R8: Linux binaries run on a fresh install of Ubuntu 22.04 and later with
  only glibc, libstdc++ and libgcc from the system: QEMU is configured with
  only the features the target needs (`--without-default-features`; the
  local default build links about 100 shared libraries) and the remaining
  libraries (for example glib, pixman) are bundled in `lib/` with an
  `$ORIGIN` run path, each with its licence text. Windows QEMU: cross build
  with MinGW-w64; if it cannot be built with the patches, `esp32s3` stays
  `not built` on Windows and a decision file says why.
- R9: `rtl_verilator` on Linux needs `perl`, `make` and a C++ compiler on
  the user's machine (Verilator's `bin/verilator` is a Perl script and builds
  `mspice-rtl` with make and g++). `list-targets` names the missing program;
  `docs/` and the installer text list the system requirement.
- R10: The package does not ship the ESP32-S3 ROM image
  (`esp32s3_rev0_rom.bin`) until its redistribution terms are settled
  (Henry, 2026-12-09). `mspice-emu` gets it on the first `esp32s3` start:
  - Download into a temporary file in the cache folder, check its SHA-256
    (pinned in the source), and only on success move it into the cache:
    Linux `$XDG_CACHE_HOME/mspice-emu` (`~/.cache/mspice-emu` when unset),
    Windows `%LOCALAPPDATA%\mspice-emu\cache`. A failed or interrupted
    download leaves no partial ROM behind.
  - `ESP32S3_ROM_PATH=<file>` overrides the download (offline use, CI). The
    SHA-256 check runs for this file too.
  - Network error or wrong hash: one error line that names the expected
    file, the expected and the found hash (or the network error), and the
    folder where a manual copy must go. The run stops; no target hangs.
  - `docs/` names the download source and says that the download goes away
    once the licence question is settled and the ROM is shipped.

## Edge cases and errors

- Package started without `perl`, `make` or the C++ compiler that
  `rtl_verilator` needs: `rtl_verilator` is not `available`; `list-targets`
  names the missing program, other targets work.
- Package started from another working directory: every target works (R7).
- ESP32-S3 ROM image: not shipped, see R10. `ESP32S3_ROM_PATH` pointing to a
  file with another hash: same error as a wrong download, nothing is
  copied into the cache.
- Two `esp32s3` starts at the same time download the ROM: both end with one
  complete ROM in the cache (temporary file per process, atomic rename).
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
- 2026-12-09: refined by Dennis: content table per platform (R1), program
  lookup next to the executable (R7), bundled libraries and Ubuntu 22.04 base
  (R8), RTL system requirement (R9), ROM terms as an edge case. Measured
  locally: Verilator install 275 MB (with debug binaries), Renode portable
  203 MB. Ubuntu 22.04 as oldest base `(assumed)`.
- 2026-12-09: Henry: the ESP32-S3 ROM is not shipped until its terms are
  settled; download on first start with SHA-256, cache, `ESP32S3_ROM_PATH`
  override, clear error (R10). Offline, `esp32s3` needs `ESP32S3_ROM_PATH`.
