# 003 - Summary

- Result: done. `bridge/src/version.rs` holds `EMU_VERSION`, `PROTOCOL_MIN`,
  `PROTOCOL_MAX` (both 0 = MSpice protocol draft) with a const assertion;
  `mspice-emu --version --json` prints
  `{"name":"mspice-emu","version":"0.0.0","protocol":{"min":0,"max":0}}`.
  README has a compatibility table; `cli/README.md` documents the JSON contract.
- Merged into: `dev`
- Version impact: Y
- Last complete progress: commit `258e4be`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-07 | Protocol range 0..0 | MSpice#004 defines protocol version 0 (draft) |
| 2026-12-07 | JSON built with `format!`, no serde | fixed keys; no new third-party crate |
| 2026-12-07 | README cell: `N` if min = max, else `MIN..MAX` | rd leaves the format open |
| 2026-12-07 | `#[allow(clippy::absurd_extreme_comparisons)]` on the const assertion only | `0 <= MAX` is always true while MIN is 0; assertion guards later changes |
| 2026-12-07 | Help line: `--version [--json]     Show the version; --json: name, version and protocol range as JSON` | C3 |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --workspace --release --locked` (Linux, Rust 1.97.0) | 51 passed, 0 failed, 0 ignored |
| `cargo fmt --check`; `cargo clippy --workspace --all-targets --locked -- -D warnings`; `cargo deny check` | exit 0; `advisories ok, bans ok, licenses ok, sources ok` |
| C1, C3, C5, C11: `version_json_prints_one_line`, `version_json_keys_in_contract_order`, `version_json_matches_cli_readme_example`, `help_shows_every_command` | pass |
| C2: `version_json_rejects_closed_stdout` (stdout = pipe with closed reader) | `error EMU007: cannot write output: ...`, exit 1 |
| C4, C6: `version_json_rejects_wrong_arguments` | pass, exact texts |
| C7: `grep -rn PROTOCOL_MIN bridge cli` | defined only in `bridge/src/version.rs` |
| C8: temp copy, `PROTOCOL_MIN = 1` | build fails: `evaluation panicked: PROTOCOL_MIN must not be greater than PROTOCOL_MAX` |
| C9, C10: `readme_table_matches_code`; temp copy with cell `0..1` | pass; fails with `README compatibility table says '0..1', code says '0'` |
| C12: temp copy, key `version` renamed `ver` | `key 'version' missing or out of order in ...` |
| C14: covered by C10/C12 (changed value makes the assertion fail) | pass |

## Test changes

- `help_shows_every_command`: expected help line for `--version` changed to
  the new text (R2 requires it).

## Not verified, open points

- Windows and macOS: CI only. C2 uses `std::io::pipe` (works on all three).
