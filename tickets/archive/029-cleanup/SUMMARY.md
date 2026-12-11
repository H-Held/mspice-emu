# 029 - Summary

- Result: done. Review of 013, 014, 015, 017, 024: 36 findings (F1 to F36).
  5 fixed (F1 to F5), 14 bugs as new tickets 030 to 036 (F6 to F19), 17 kept
  with reason (F20 to F36). No behaviour change: same simavr bridge output,
  same error codes and texts, no expected test value changed.
- Merged into: `dev`
- Version impact: none (CHANGELOG entry marked `(Z)`, the format needs one)
- Report: [docs/reviews/2026-12-11-029-cleanup.md](../../../docs/reviews/2026-12-11-029-cleanup.md)
  (full findings table, changes, benchmarks, skipped files).
- Base: `dev` `41458e9`.

## Findings

Full table with file, kind, finding and result: see the report. Short form:

| # | File | Kind | Result |
|---|---|---|---|
| F1 | `simavr/bridge.c` | duplication (UCSR0C decode twice) | fixed `7e95183` |
| F2 | `simavr/bridge.c` | unclear structure (`read_line` in ADC section) | fixed `7e95183` |
| F3 | `simavr/bridge.c` | other (`add_level` searches on) | fixed `7e95183` |
| F4 | `cli/tests/avr.rs` | duplication (avr-gcc fixture build) | fixed `f0192ae` |
| F5 | `tools/hygiene/tests/fetch.rs` | duplication (`FETCH003` text 5 times) | fixed `af1e341` |
| F6 | `simavr/bridge.c` | bug (simavr timer pool: inputs lost) | new ticket 030 |
| F7 | `simavr/bridge.c` | bug (reserved parity mode) | new ticket 031 |
| F8, F9 | `bridge/src/radio/medium.rs`, `docs/radio.md` | bug (`tune` time, call order) | new ticket 032 |
| F10 | `bridge/src/radio/medium.rs` | bug (closed node receives) | new ticket 033 |
| F11 to F13 | `bridge/src/radio/` | bug (`-inf` in trace, lost lines, no line without receiver) | new ticket 034 |
| F14 to F18 | `bridge/src/radio/config.rs`, `docs/radio.md` | bug, other (reader) | new ticket 035 |
| F19 | `bridge/src/radio/medium.rs` | bug (band edge) | new ticket 036 |
| F20 | `scripts/fetch.sh` | duplication | kept: locked (018, 021) |
| F21 | `bridge/src/session.rs` | performance | kept: locked (023) |
| F22 | `bridge/src/protocol/endpoint.rs` | duplication | kept: locked (016, 023) |
| F23, F24 | `bridge/tests/sample_after_event.rs`, `sample.rs` | duplication, naming | kept: locked (023) |
| F25 to F32 | `bridge/src/radio/`, `bridge/tests/radio*.rs` | dead code, structure, naming, performance, missing and duplicate tests | kept: locked (023); F30 not exact duplicates |
| F33 | `bridge/src/radio/medium.rs` | other (model) | kept: documented decisions of 024 |
| F34, F35 | `simavr/bridge.c` | dead code (maybe), other | kept: simavr/libelf behaviour |
| F36 | `cli/tests/avr.rs` | other (temp folders) | kept: harmless, same pattern everywhere |

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-11 | whole `bridge/` treated as locked | 023 lists `bridge/` in `Affected areas` (R5, eval C8) |
| 2026-12-11 | review report in `docs/reviews/` and CHANGELOG entry although `docs/` and `CHANGELOG.md` are in 018/021/023 areas | ordered by Henry (2026-12-11) and the merge rules; new file and one new section, no overlap with their changes |
| 2026-12-11 | benchmark: release build, median of 3 runs | TESTING.md; no other Rust benchmark rule in the repo |
| 2026-12-11 | 14 bugs grouped into 7 tickets | same file and same fix area per ticket |
| 2026-12-11 | local `downloads/` with fresh simavr bridge build | the shared build predates emu#014; avoids changing the shared folder |

## Eval checks

| # | Result |
|---|---|
| C1 | pass: findings table here and in the report |
| C2 | pass: every changed code file has a finding (F1 to F5); `tickets/`, `docs/reviews/`, CHANGELOG are ticket admin |
| C3 | pass: see Tests |
| C4 | pass: negative tests of 013 and 014 green and fail without their fix; 015, 017, 024 code unchanged |
| C5 | pass: no behaviour change (bridge output compared md5); bugs F6 to F19 link tickets 030 to 036 |
| C6 | pass: no test merged or removed |
| C7 | pass: no expected value, tolerance, skip or golden file changed |
| C8 | pass: no file of `bridge/`, `scripts/`, `qemu/`, `examples/`, `THIRD_PARTY.md` changed; in `docs/` only the new report |

## Tests

| Command | Result |
|---|---|
| `cargo test --workspace --release --locked --no-fail-fast` (Linux, local simavr build, no QEMU/Renode build) | 210 passed, 31 failed: `esp32.rs` 14 and `stm32.rs` 17, which need the emulator builds (same on base: 209 passed, 32 failed incl. the stale-bridge AVR test) |
| `cargo test --release --locked -p mspice-emu --test avr` | 16 passed |
| `cargo fmt --all --check`; clippy Rust 1.100 in Docker `-D warnings` | pass |
| Negative: fix of 013 / 014 taken out (temporary) | `rejects_destination_with_trailing_slash`, `elf_device_name_without_nul_is_emu011` fail |

## Test changes

- None (helpers only, no expectation changed, no test merged or removed).

## Skipped files for the next cleanup

- `bridge/` (023; `endpoint.rs`, `tests/protocol.rs` also 016; `target.rs`,
  `qemu.rs` also 021), `scripts/` (018, 021), `docs/` (018, 021, 023).
  Kept findings F20 to F32 are candidates once these locks are gone.
