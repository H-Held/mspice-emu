# Test changes

Every permitted change of an existing expectation, limit or golden file, and
every skip. Rule:
[WORKFLOW.md](WORKFLOW.md#test-manipulation-is-forbidden). Never remove rows.

| ID | Date | Test | Change | Evidence | Proof that it still detects errors | Commit | Skip removed by |
|---|---|---|---|---|---|---|---|
| TC-005-1 | 2026-12-08 | `cli/tests/cli.rs` (`list_targets_shows_status_of_every_target`, `help_shows_every_command`, `rejects_unknown_and_planned_targets`), `bridge/tests/target.rs` (list, planned count, start of available targets) | atmega328p no longer `planned`: status `not built` without build, removed from planned list; help shows `--firmware`; start test limited to targets without files | emu#005 `rd.md` R1 (atmega328p startable), R6 (`--firmware`) | status code changed back to `planned` in a temp copy: `list_targets_shows_status_of_every_target` fails | commit with trailer `Test-Change: TC-005-1` on `ticket/005-avr-simavr` | - |
| TC-005-2 | 2026-12-08 | `cli/tests/avr.rs` (module `speed_medium`, 12 tests, and their helpers) | compiled only on Linux (`#[cfg(target_os = "linux")]`); assertions unchanged; on Windows and macOS `missing_build_is_emu008` checks the `EMU008` text | decision 2026-12-08-005 point 3 (Henry); emu#005 `rd.md` R9; simavr builds only on Linux (`scripts/fetch-avr.sh`) | Linux: same 15 tests in `avr`, 103 in the workspace, all pass; without the build they still fail with `EMU008` (C19). Windows: clippy `-D warnings` clean for `x86_64-pc-windows-gnu` | commit with trailer `Test-Change: TC-005-2` on `ticket/005-avr-simavr` | - (platform limit by decision, not a skip) |
