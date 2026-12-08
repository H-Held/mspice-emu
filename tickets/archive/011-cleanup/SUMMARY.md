# 011 - Summary

- Result: done. Review of 001 to 005: 30 findings (F1 to F30). 18 fixed (F27 in part)
  (test helpers, unneeded allows, duplicated texts and constants, README
  state, 3 new test checks), 5 bugs as new tickets 013 to 017, the rest kept
  with reason. No behaviour change: same CLI output, error codes and texts.
- Merged into: `dev`
- Version impact: none
- Last complete progress: `PROGRESS.md` on the ticket branch (`709ccae`),
  replaced by this summary.

## Scope

Code of 001 to 005 and code it touches: `bridge/`, `cli/`, `tools/hygiene/`,
`simavr/bridge.c`, `scripts/`, `README.md`. Review: own reading plus two
read-only review passes; every finding checked against the code. No other
ticket locked, so no file skipped (R5).

## Findings

| # | File | Kind | Finding | Result |
|---|---|---|---|---|
| F1 | `scripts/fetch.sh` | bug | destination ending in `/` passes the check (`fetch.ps1` rejects it with `FETCH003`): wrong `FETCH002`, or exit 0 with only `.part` left | new ticket 013 |
| F2 | `simavr/bridge.c` | bug | `elf_device` copies the device name with `%s` without bound: reads past the section if no NUL | new ticket 014 |
| F3 | `bridge/src/protocol/endpoint.rs` | bug (latent) | a `Stop::Sample` after output events in one advance is dropped | new ticket 015 |
| F4 | same | bug | `checkpoint` offered through `Endpoint::new` and agreed still gives `P0008` in `idle` | new ticket 016 |
| F5 | `bridge/src/session.rs` | bug (possible) | partial frame watches only `T_FRAME`, `T_REPLY` of `value` ignored | new ticket 017 (check DRAFT 3.3) |
| F6 | `cli/tests/serve.rs`, `cli/tests/avr.rs` | duplication | `finish`, spawn and `listening on` parsing copied | fixed: `cli/tests/common/mod.rs` |
| F7 | `tools/hygiene/tests/fetch.rs`, `common/mod.rs` | duplication | `Output` to `(code, stdout, stderr)` twice | fixed: `common::outcome` |
| F8 | `cli/tests/serve.rs`, `avr.rs`, `tools/hygiene/tests/check.rs`, `repo.rs`, `fetch.rs` | other (unneeded allow) | `expect_used`, `panic` and whole allows not needed | fixed (clippy Linux and Windows clean) |
| F9 | `cli/src/commands.rs` | duplication | default `tcp:127.0.0.1:0` written twice | fixed |
| F10 | `tools/hygiene/src/lib.rs` | unclear structure | `check_third_party` builds `Finding` by hand, others use `finding()` | fixed |
| F11 | same | naming | `std::collections::BTreeSet` written out, `BTreeMap` imported | fixed |
| F12 | same | unclear structure | two `if !docs` blocks in a row | fixed (one block, same push order) |
| F13 | `simavr/bridge.c` | duplication | `uart_format` and `uart_bits_per_frame` both decode UCSR0C; `read_line` in the ADC section | kept: small, C code is checked only by the Linux simavr tests; next cleanup |
| F14 | `simavr/bridge.c` | dead code (maybe) | `avr->frequency` set twice | kept: depends on simavr 1.7 `avr_load_firmware`, not verified |
| F15 | `tools/hygiene/src/main.rs` | missing test | `-h` not tested | fixed: `help_and_clean_directories` checks `-h` equals `--help` |
| F16 | `README.md` | stale comment | "no emulator and no protocol yet"; `bridge/` row "later: protocol"; `scripts/` row misses the AVR scripts | fixed |
| F17 | `bridge/src/transport.rs` | other (unneeded allow) | `#[allow(unreachable_patterns)]` on an always reachable arm | fixed |
| F18 | same | duplication | "invalid listen address" text built twice | fixed: `invalid_address` |
| F19 | same | duplication | Unix and TCP accept/refuse code alike | kept: platform code (Unix only), behaviour per platform; risk higher than gain |
| F20 | `bridge/src/protocol/message.rs` | duplication | `obj.get(k).map(...).transpose()` five times | kept: order of checks decides the error text; next cleanup with care |
| F21 | same | duplication | "unknown field" error built in `keys` and `not_allowed` | fixed: `unknown_field` |
| F22 | same | duplication | `StopReason`, `Polarity` text mapping in encoder and decoder | kept: medium risk, error texts of the decoder |
| F23 | `bridge/src/protocol/endpoint.rs` | duplication | default `T_REPLY` `10_000` twice | fixed: `DEFAULT_TIMEOUT_MS` |
| F24 | same | unclear structure | mode searched again after `pinmap.check()`, unreachable fallback | kept: needs `Mode::parse` visibility change |
| F25 | `endpoint.rs`, `simavr.rs` | duplication | `Level` to 0/1 in four places | kept: across modules, small gain |
| F26 | `bridge/src/script.rs` | naming | fields `pub(crate)` but used only inside the file | fixed (private) |
| F27 | `bridge/src/protocol/frame.rs`, `item.rs` | other | unneeded `SyntaxError` import and annotation; map key writing repeats the text arm | import fixed; `item.rs` kept (one arm) |
| F28 | `bridge/Cargo.toml`, `bridge/src/lib.rs` | stale comment | description and crate doc miss simavr adapter, session, transports | fixed (crate not published) |
| F29 | `bridge/src/protocol/frame.rs` | missing test | `pending_cr` branch (JSON line of maximum length, `\r`, then `\n`) | fixed: `json_line_of_maximum_length_with_crlf_split` |
| F30 | `bridge/src/protocol/item.rs` | missing test | CBOR float16/float32 decode and duplicate CBOR keys | fixed: `cbor_short_floats_and_duplicate_keys` |

## Eval checks

| # | Result |
|---|---|
| C1 | pass: findings table above, every row with file, kind, result |
| C2 | pass: every changed code file has a finding; `tickets/` changes are ticket admin |
| C3 | pass: see Tests |
| C4 | pass: negative tests of 001 to 005 unchanged and green (EMU, FETCH, HYG and P codes, texts unchanged) |
| C5 | pass: no behaviour change; bugs F1 to F5 link tickets 013 to 017 |
| C6 | pass: no test merged or removed, no `Test-Change` needed |
| C7 | pass: no expected value, tolerance or skip changed; only helpers moved and allows removed |
| C8 | pass: no ticket locked besides 011 |

## Tests

| Command | Result |
|---|---|
| `cargo test --workspace --locked --no-fail-fast` (Linux, without simavr build) | 93 passed, 12 failed: the AVR tests, which fail by design without `fetch-avr.sh` (R9 of 005) |
| `cargo test -p mspice-emu --test avr --locked` (Linux, simavr build of `dev`, `bridge.c` unchanged) | 15 passed |
| `cargo fmt --all --check`; `cargo clippy --workspace --all-targets --locked -- -D warnings`, Linux and `--target x86_64-pc-windows-gnu` | pass |
| Negative: `pending_cr` forced false, float16 subnormal scale changed (temporary) | both new tests fail |

CI run 48171898316 (`709ccae`): all jobs success (ubuntu-24.04 with AVR
tests, macos-15, windows-2025, dependencies and licences).

## Test changes

- None (no expectation changed, no test merged or removed).

## Skipped files for the next cleanup

- None (no other locks). Kept findings F13, F14, F19, F20, F22, F24, F25,
  F27 (`item.rs`) are candidates for the next cleanup.
