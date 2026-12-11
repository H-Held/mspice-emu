# 028 - Progress

Updated: 2026-12-11 22:00 UTC

## State

- Done: message `power` in the codec (DRAFT.md 9.14), `Stop::Power` /
  `PowerEvent` in the adapter interface, endpoint sends `power` only when
  agreed (otherwise dropped, no early stop), holds a change reported after
  the horizon and sends it in a later horizon with `t` unchanged (R4).
  Line protocol `power <t> <domain> <state> <clock_hz|0> [<detail>]`.
  Script statement `power` for the scripted target, which offers `power`.
  Conformance vectors of MSpice copied to `bridge/tests/conformance/`.
- Open: simavr (SLEEP, SMCR), QEMU ESP32/ESP32-S3 (WAITI, light/deep sleep,
  CPU clock), Renode STM32 (WFI, STOP/STANDBY, RCC clock), example firmware
  per target, trace tests, docs, CHANGELOG.

## Next step

simavr bridge: power events, AVR example firmware with SLEEP.

## Decisions and assumptions

- 2026-12-11: the emulators always report power changes; the endpoint drops
  them when the engine did not agree `power` (one filter in one place).

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test -p mspice-emu-bridge` | 193 passed, 0 failed |

## Test changes

- TC-028-1: `MESSAGE_TYPES` 14, scripted target offers `power` (R1).

## Open problems
