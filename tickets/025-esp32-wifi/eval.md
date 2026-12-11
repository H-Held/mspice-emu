# 025 - Wi-Fi on ESP32 and ESP32-S3 - Eval

## Setup

Commands from `docs/TESTING.md`; host test HTTP server started by the test.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1, R2 | positive | STA connect to the simulated AP | `IP_EVENT_STA_GOT_IP` within 5 s simulated time |
| C2 | R1 | negative | wrong PSK | disconnect reason auth failure printed by firmware, emulator exit 0 |
| C3 | R1 | positive | AP mode, second node connects | both report connected |
| C4 | R3 | negative | move AP to 10 km in config | scan empty, no connection |
| C5 | R3 | positive | wall 20 dB | RSSI reported by firmware 20 dB lower ±2 dB |
| C6 | R4 | positive | `examples/esp32s3-wifi-http/` | UART shows the test page body |
| C7 | R2 | negative | host bridge disabled by test | `EMU070` `wifi host bridge unavailable: ...`, STA still gets IP from the simulated AP |
| C8 | R4 | negative | example with host server stopped | firmware prints HTTP connect error, emulator exit 0 |

## Required tests

- `all`

## Done when

- All checks pass; chosen approach recorded in `SUMMARY.md`; docs and CHANGELOG (Y).
