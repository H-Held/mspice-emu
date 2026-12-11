# 028 - Endpoints send `power` messages - Eval

## Setup

Commands from `docs/TESTING.md`; test engine from the bridge tests.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `hello` of each endpoint | capabilities include `power` |
| C2 | R1 | negative | engine without `power` | trace has no `power` message |
| C3 | R2, R5 | positive | ESP32-S3 state-cycle firmware | trace: `cpu active` → `light_sleep` → `active` with `clock_hz` change, times equal firmware log ±1 µs |
| C4 | R3, R5 | positive | STM32G0 firmware with WFI and STOP | trace: `run` → `sleep` → `run` → `stop` |
| C5 | R3, R5 | positive | ATmega328P firmware with SLEEP | trace: `active` → `power_down` → `active` on INT0 |
| C6 | R4 | negative | state change requested past the horizon (test engine) | message sent after next `advance`, `t` unchanged; no `P0007` |
| C7 | R5 | negative | temp copy of the expected trace with one state swapped | trace test fails |
| C8 | R2 | negative | firmware without sleep calls | only the initial `cpu active` message |
| C9 | R3 | negative | STM32 firmware busy loop | no `sleep` message |
| C10 | R4 | positive | ESP32-S3 sleep entry | `t` equals the instruction time from the emulator log ±1 instruction |

## Required tests

- `all`

## Done when

- All checks pass; docs and CHANGELOG (Y).
