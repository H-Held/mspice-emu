# 002 - Summary

- Result: done. `mspice-emu-hygiene check <dir>` (crate `tools/hygiene`, std
  only) with HYG000 to HYG009; `tools/hygiene/tests/repo.rs` runs it on the
  repository in every `cargo test`. `scripts/fetch.sh` and `scripts/fetch.ps1`
  with pinned SHA-256 into `downloads/` (ignored). `THIRD_PARTY.md` has the
  table "External programs (not part of this repository)". No
  `.hygiene-allow` entry.
- Merged into: `dev`
- Version impact: Z
- Last complete progress: no `PROGRESS.md` was pushed before the code commit
  `6f384a6`; this summary replaces it.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-07 | `.git` skipped at every depth (submodules), `target/` and `downloads/` only at the top | a nested `target/` must not hide files |
| 2026-12-07 | HYG004 checks directory components only, not the file name; first match reported | rd: "vendor SDK directory" |
| 2026-12-07 | HYG006 skips `*.md` and `LICENSE*` like HYG003 | tickets and docs quote the forbidden include lines; otherwise R12 fails |
| 2026-12-07 | `qemu/` HYG005 text: `expected 'GPL-2.0-or-later' or 'GPL-2.0-only'` | two allowed values |
| 2026-12-07 | SPDX value = rest of the line, without trailing `*/` or `-->` | C comments |
| 2026-12-07 | simavr dependency in `Cargo.toml`: key `simavr`, `simavr-*`, `simavr_*`, also `[...dependencies.simavr]` | catches `-sys` crates |
| 2026-12-07 | HYG008: whole words `curl`, `wget`, `Invoke-WebRequest`, case-insensitive | no hit on words like `curly` |
| 2026-12-07 | Extra usage texts: `missing directory`, `unknown command '<x>'`, `unexpected argument '<x>'`, all with `; see 'mspice-emu-hygiene --help'`; a file as `<dir>` gives `directory '<dir>' not found` | rd names only two texts |
| 2026-12-07 | Findings: stdout empty, stderr only finding lines; per file path findings first, then line order | C4 says "stderr has exactly" |
| 2026-12-07 | `fetch.sh` prints `fetch: <dest> downloaded` on success; writes `<dest>.part` first; also rejects `./` components and an absolute path | rd names only the "already present" text |
| 2026-12-07 | Hygiene sources and tests build forbidden patterns from parts (`concat!`) | the repository checks itself |

## Rejected approaches

- Scanning `.gitignore` to skip files: the check must see what is on disk.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --workspace --release --locked` (Linux, Rust 1.97.0) | 42 passed, 0 failed, 0 ignored (new: check 16, fetch 2, repo 1) |
| `cargo fmt --check`; `cargo clippy --workspace --all-targets --locked -- -D warnings` | exit 0 |
| `cargo deny check` (0.22.2) | `advisories ok, bans ok, licenses ok, sources ok` |
| `cargo tree --locked` | only the 3 own crates, no third-party crate |
| `target/release/mspice-emu-hygiene check .` | `hygiene: ok (84 files)` |
| C1 to C16, C18 to C24 | covered by `tests/check.rs`, `tests/fetch.rs`, `tests/repo.rs` with the exact texts of `eval.md` |
| C25: temp copy with `rom.bin`, `cargo test -p mspice-emu-hygiene --release --locked --test repo` | FAILED as expected, output `error HYG001: rom.bin: binary or archive file type '.bin' is not allowed; download it with scripts/fetch.sh instead` |
| C27: temp copy, expected text of `file_size_hyg002` changed | that test fails on its assertion |

## Test changes

None.

## Not verified, open points

- C17 not run: `scripts/fetch.ps1` was not executed (no Windows, no `pwsh`).
  `Invoke-WebRequest` may not accept `file://` URLs; check with C17 on Windows.
- `tests/fetch.rs` runs on Unix only (needs `sh`, `curl`).
- Windows and macOS runs of the hygiene tests: CI only.
- Extension `.hex` is in HYG001; `.gitignore` keeps
  `examples/**/expected/*.hex` trackable. Such files need a `.hygiene-allow`
  entry (Henry's decision) or another format when they come.
