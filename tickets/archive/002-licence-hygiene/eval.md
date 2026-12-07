# 002 - Licence hygiene check and pinned downloads - Eval

## Setup

Rust 1.100.0, `cargo-deny` 0.22.2, POSIX shell with `curl`. Build:
`cargo build --release --locked -p mspice-emu-hygiene`. Binary:
`target/release/mspice-emu-hygiene`. Fixtures are made in a temp directory
`$T` (`T=$(mktemp -d)`) at check time, for example `head -c 100 /dev/zero >
$T/rom.bin`. Nothing here is committed. Remove `$T` afterwards.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `mspice-emu-hygiene check .` in the repo; `check $T` on an empty `$T` | exit 0; `hygiene: ok (N files)` with N>0; `hygiene: ok (0 files)` |
| C2 | R1 | negative | `mspice-emu-hygiene`; `mspice-emu-hygiene check $T/none` | exit 2 each; stderr `error HYG000: missing command; see 'mspice-emu-hygiene --help'` and `error HYG000: directory '$T/none' not found`; stdout empty |
| C3 | R2 | positive | `T` holds `a.txt` (text) | exit 0 |
| C4 | R2 | negative | `T` holds `rom.bin` (zeros) and `blob.dat` (bytes `61 00 62`) | exit 1; stderr has exactly `error HYG001: blob.dat: binary content (NUL byte) is not allowed; download it with scripts/fetch.sh instead` and `error HYG001: rom.bin: binary or archive file type '.bin' is not allowed; download it with scripts/fetch.sh instead`; same for `x.dcp` |
| C5 | R3 | positive | `T/big.txt` of 1048576 bytes of `a` | exit 0 |
| C6 | R3 | negative | `T/big.txt` of 1048577 bytes | exit 1; `error HYG002: big.txt: file is 1048577 bytes, limit is 1048576` |
| C7 | R4 | positive | `T/NOTE.md` line `mentions SLA0044` | exit 0 (docs may name it) |
| C8 | R4 | negative | `T/x.c` line 3 `/* SLA0044 */`; also `T/y.c` with `ultimate liberty` | exit 1; `error HYG003: x.c:3: forbidden licence marker 'SLA0044'`; second marker reported lowercase-insensitively |
| C9 | R5 | positive | `T/src/foo.txt` | exit 0 |
| C10 | R5 | negative | `T/esp-idf/a.txt`; `T/Drivers/STM32F4xx_HAL_Driver/b.txt`; `T/STM32CubeF4/c.txt` | exit 1; `error HYG004: esp-idf/a.txt: vendor SDK directory 'esp-idf' is not allowed; build against a downloaded copy`, and the same form for the other two |
| C11 | R6 | positive | `T/bridge/a.rs` with `// SPDX-License-Identifier: GPL-2.0-or-later`; `T/simavr/b.c` with `GPL-3.0-or-later`; `T/qemu/c.c` with `GPL-2.0-only` | exit 0 |
| C12 | R6 | negative | `T/bridge/d.rs` without SPDX; `T/bridge/e.rs` with `GPL-3.0-or-later`; `T/simavr/f.c` with `GPL-2.0-or-later` | exit 1; `error HYG005: bridge/d.rs: missing SPDX-License-Identifier in first 10 lines`; `error HYG005: bridge/e.rs: licence 'GPL-3.0-or-later' not allowed in this folder, expected 'GPL-2.0-or-later'`; `error HYG005: simavr/f.c: licence 'GPL-2.0-or-later' not allowed in this folder, expected 'GPL-3.0-or-later'` |
| C13 | R7 | positive | `T/simavr/s.c` with `#include "sim_avr.h"` and SPDX GPL-3.0-or-later | exit 0 |
| C14 | R7 | negative | `T/qemu/h.c` line 1 `#include "sim_avr.h"`; `T/bridge/Cargo.toml` line 5 `simavr = "1"`; `T/simavr/q.c` line 1 `#include "hw/core/cpu.h"` | exit 1; `error HYG006: qemu/h.c:1: simavr (GPL-3.0) code must stay in simavr/`; same for `bridge/Cargo.toml:5`; `error HYG006: simavr/q.c:1: simavr/ must not use QEMU code` |
| C15 | R8 | positive | `printf hello > $T/src.txt`; `H=$(sha256sum $T/src.txt \| cut -d' ' -f1)`; in a copy of the repo run `sh scripts/fetch.sh file://$T/src.txt $H downloads/t.txt` twice | exit 0 both; `downloads/t.txt` is `hello`; second run prints `fetch: downloads/t.txt already present` |
| C16 | R8 | negative | in the copy: wrong hash (64 zeros); `file://$T/none`; dest `../x.txt`; hash `abc`; no arguments | exit 1,1,1,2,2; stderr `error FETCH001: sha256 mismatch for downloads/t2.txt: expected 000...0, got <H>` and `downloads/t2.txt` does not exist; `error FETCH002: download failed for file://$T/none`; `error FETCH003: destination must be inside downloads/`; `error FETCH000: sha256 must be 64 lowercase hex digits`; `error FETCH000: usage: fetch.sh <url> <sha256> <dest>` |
| C17 | R8 | positive | on Windows: same as C15 with `pwsh scripts/fetch.ps1` (others: not run, say so) | same results |
| C18 | R9 | positive | `T/scripts/get.sh` with `sh scripts/fetch.sh $URL $H downloads/a` | exit 0 |
| C19 | R9 | negative | `T/scripts/bad.sh` line 2 `curl -O https://example.invalid/x` | exit 1; `error HYG008: scripts/bad.sh:2: direct download; use scripts/fetch.sh with a pinned SHA-256` |
| C20 | R10 | positive | repo `THIRD_PARTY.md`; table has rows QEMU, simavr, Renode, Verilator with all 5 cells | exit 0 |
| C21 | R10 | negative | `T/THIRD_PARTY.md` with a row whose Licence cell is empty; one without the table | exit 1; `error HYG009: THIRD_PARTY.md:<line>: external program row has empty column 'Licence'`; `error HYG007: THIRD_PARTY.md: table 'External programs' not found` |
| C22 | R11 | positive | `T/rom.bin` and `T/.hygiene-allow` with `rom.bin test fixture` | exit 0 |
| C23 | R11 | negative | `.hygiene-allow` line `rom.bin` (no reason); allow line for a file with `SLA0044` | exit 2 with `error HYG000: .hygiene-allow:1: entry needs a path and a reason`; second case: HYG003 still reported |
| C24 | R12 | positive | `cargo test --workspace --release --locked` | pass, includes `tools/hygiene/tests/repo.rs` |
| C25 | R12 | negative | temp copy of the repo with an added `rom.bin`; `cargo test -p mspice-emu-hygiene --release --locked --test repo` | test fails, output contains `error HYG001: rom.bin: binary or archive file type '.bin' is not allowed` |
| C26 | all | positive | `cargo fmt --check`; `cargo clippy --workspace --all-targets --locked -- -D warnings`; `cargo deny check`; `cargo tree --locked` | exit 0; no new third-party crate |
| C27 | all | negative | temp copy: change one expected text in a hygiene test | that test fails on its assertion |

## Required tests

- all

## Done when

- All checks and required tests pass. C17 only on Windows, else stated "not run".
