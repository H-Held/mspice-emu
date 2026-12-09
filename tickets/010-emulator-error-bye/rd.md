# 010 - Emulator errors as `bye` with the new draft code

- Status: blocked
- Difficulty: medium (small change in the endpoint, all targets, tests)
- Task: none
- Requested by: Henry
- Locked by: none
- Base: dev
- Branch: ticket/010-emulator-error-bye
- Merge into: dev
- Needs: MSpice#043: draft code for endpoint-internal errors on MSpice `dev`;
  emu#007 and emu#008 merged (their run-ending codes are part of R1)
- Related: emu#005
- Decision: [2026-12-08-005-avr-pwm-emu012](../../decisions/closed/2026-12-08-005-avr-pwm-emu012.md) point 2 (2A now, 2C later);
  [2026-12-09-008-rtl-licence-ci-finish](../../decisions/closed/2026-12-09-008-rtl-licence-ci-finish.md) point 2
- Version impact: Y

## Goal

Today an emulator error (example `EMU012`: ADC channel without node) closes the
connection without `bye`. MSpice sees only "connection lost"; the reason is in
emu's stderr. With the new draft code (MSpice#043) the endpoint sends `bye`
with that code and the `EMU...` text, so the engine shows the reason.

## Requirements

- R1: Every adapter error that ends a session after `hello` (all `EMU...`
  codes that do so today) sends `bye` with `reason` `"error"`, the code of
  MSpice#043 and text `EMU<nnn>: <message>` (same message as stderr today),
  then closes. At least these codes, on every target that has them:
  `EMU012` (ADC channel without mapped node; AVR and STM32, decision
  2026-12-09-007 point 4) and `EMU026` (RTL design called `$finish`). Any
  other `EMU...` code that ends a session after `hello` on `dev` when this
  ticket starts belongs to R1 too; list them in `PROGRESS.md`.
- R2: stderr line and exit code stay as today.
- R3: Errors before `hello` (start, bad firmware) unchanged.

## Edge cases and errors

- Socket already broken: no `bye`, no hang; stderr and exit as today.

## Affected areas

- `bridge/` (endpoint), tests of all targets, `CHANGELOG.md`.

## Out of scope

- New `EMU` codes. Changes to the draft (MSpice#043).

## Decisions and assumptions

- 2026-12-08: Henry: 2A for emu#005, 2C later; this ticket is 2C on the emu side.
- 2026-12-09: Henry: R1 names `EMU012` (all targets) and `EMU026` explicitly
  (decisions 2026-12-09-007 point 4, 2026-12-09-008 point 2).
