# 028 - Endpoints send `power` messages: ESP32, ESP32-S3, STM32, AVR

- Status: blocked
- Difficulty: hard (sleep and clock hooks in three emulator back ends; radio TX/RX states from 024)
- Task: none
- Requested by: Henry
- Locked by: none
- Base: dev
- Branch: ticket/028-power-state-events
- Merge into: dev
- Needs: MSpice#097 (`power` message and capability in the protocol draft on MSpice `dev`)
- Related: MSpice#106 (engine side), 024–027 (radio states)
- Decision: none
- Version impact: Y

## Goal

MSpice#106 makes the supply current follow the firmware. For that, the
endpoints must report when the firmware changes power state.

## Requirements

- R1: Capability `power` offered by all endpoints in `hello`.
- R2: ESP32-S3 (and `esp32` after 021): `power` for domain `cpu` on
  light sleep, deep sleep, wake, CPU clock change (`clock_hz`); domain
  `radio` with `tx`/`rx`/`idle` from the radio medium when 024–027 are
  present.
- R3: STM32 (Renode): `cpu` states `run`, `sleep` (WFI), `stop`, `standby`,
  clock changes from RCC; AVR (simavr): `active`, `idle`, `power_down`
  from the SLEEP instruction and SMCR.
- R4: Times exact to the instruction that caused the change; messages
  follow the draft rules (`t` inside the horizon).
- R5: Example firmware per target that cycles through states, with a
  protocol trace test (emu#012) of the expected `power` sequence.

## Edge cases and errors

- Engine does not agree `power`: no `power` messages are sent (P0009 never triggered by the endpoint).
- State change while the endpoint waits for `advance`: message held until the next horizon, `t` unchanged.

## Affected areas

- `qemu/`, `renode/`, `simavr/` hooks, `bridge/` protocol encoder, example firmware, docs, `CHANGELOG.md`.

## Out of scope

- Current values (they live in the MSpice library, MSpice#106).

## Decisions and assumptions

- 2026-12-11: Domain and state names as in MSpice#097 examples (assumed).
