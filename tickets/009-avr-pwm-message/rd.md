# 009 - AVR target: `pwm` message for timer PWM, notice for long edge-only runs

- Status: blocked
- Difficulty: hard (timer mode detection in the simavr bridge, start and stop of PWM trains, exact times)
- Task: none
- Requested by: Henry
- Locked by: none
- Base: dev
- Branch: ticket/009-avr-pwm-message
- Merge into: dev
- Needs: emu#005: AVR target with simavr on `dev`
- Related: MSpice#041
- Decision: [2026-12-08-005-avr-pwm-emu012](../../decisions/closed/2026-12-08-005-avr-pwm-emu012.md) point 1 (Henry: 1A, `pwm` later)
- Version impact: Y

## Goal

emu#005 reports timer PWM edge by edge. Exact, but slow for long runs: 976.6 Hz
PWM gives 1953 edges per simulated second per pin. With capability `pwm` the
endpoint sends one `pwm` message (DRAFT 9.6) per change of period or duty.
Without `pwm` (engine did not agree) the user gets a notice when edge mode
makes the run long.

## Requirements

- R1: Capability `pwm` offered in `hello` for AVR timer output pins
  (Timer0 `OC0A`, `OC0B`; Timer1 `OC1A`, `OC1B`; Timer2 `OC2A`, `OC2B`).
- R2: Bridge detects PWM modes from timer registers (fast PWM, phase correct
  PWM, 8 and 10 bit, `ICR1`/`OCR1A` top) and compare output mode. On start,
  change of period, duty or polarity: one `pwm` message with exact
  `period_ps`, `high_ps`, `polarity`, `t` at the cycle of the first period.
  Timer stop or pin back to normal port: `edge` with the final level.
- R3: Times exact to 1 CPU cycle (62500 ps), as emu#005 R2/R3. Example `pwm`
  of emu#005: `period_ps` 1024000000, `high_ps` 260000000.
- R4: Engine did not agree `pwm`: edges as in emu#005. Notice when one
  `advance` horizon would give more than `pwm_notice_edges` edges on one pin
  (default 100000, assumed; option `--pwm-notice-edges <n>`, 0 = off).
  Once per pin per run, stderr:
  `notice EMU020: pin <pin> sends PWM edge by edge (<f> Hz, about <n> edges in this horizon); the engine capability 'pwm' would be faster`.
- R5: Determinism: two runs give identical message lists, with and without `pwm`.
- R6: Same waveform: edges reconstructed from the `pwm` messages equal the
  edge list of the edge-only run, exact to the ps.

## Edge cases and errors

- Duty 0 % or 100 %: `pwm` with `high_ps` 0 or `period_ps` (DRAFT 9.6), no edges.
- Duty change in the middle of a period: new `pwm` at the cycle where the new compare value takes effect (AVR double buffering of `OCRnx`).
- Timer mode not supported (for example CTC toggling): edges as before, no `pwm`; no error.

## Affected areas

- `simavr/bridge.c`, AVR adapter in `bridge/`, `cli/tests/avr.rs` (`speed_medium`), `docs/`, `CHANGELOG.md`.

## Out of scope

- `pulses` message. Other targets (006 to 008 have own tickets). Engine side in MSpice.

## Decisions and assumptions

- 2026-12-08: Henry: PWM as edges is enough for emu#005; `pwm` in a later ticket; user should get a notice when edge mode makes the run long.
- (assumed) Notice threshold 100000 edges per horizon and code EMU020. Change if EMU020 is taken.
