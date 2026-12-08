# 011 - Cleanup after 001 to 005 - Eval

## Setup

Commands from `docs/TESTING.md`. Base commit = `dev` at lock time, noted in
`PROGRESS.md`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | read `SUMMARY.md` | findings list exists, every finding has file, kind and result |
| C2 | R1 | negative | compare findings with `git diff <base>..HEAD` | no changed file without a finding |
| C3 | R2 | positive | all commands in `docs/TESTING.md` | all pass, summary lines in `SUMMARY.md` |
| C4 | R2 | negative | run the negative tests of the 5 tickets | same error codes and messages as on base |
| C5 | R3 | negative | `git diff <base>..HEAD` | no behaviour change; every bug finding links its own ticket |
| C6 | R4 | positive | `git log <base>..HEAD --grep=Test-Change` | every merged or removed test has a commit with trailer and an entry in `docs/TEST_CHANGES.md` |
| C7 | R4 | negative | `git diff <base>..HEAD` on tests | no expected value, tolerance, skip or golden file changed |
| C8 | R5 | negative | compare diff with `Affected areas` of locked tickets | no overlap |

## Required tests

- all

## Done when

- All checks and required tests pass.
