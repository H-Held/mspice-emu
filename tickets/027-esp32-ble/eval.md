# 027 - Bluetooth Low Energy on ESP32 and ESP32-S3 - Eval

## Setup

Commands from `docs/TESTING.md`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1, R4 | positive | `examples/esp32s3-ble-sensor/` with the phone script | phone log shows 10 notifications with increasing values |
| C2 | R2 | negative | script waits for device `nope` | `EMU080` `ble device 'nope' not found within 10 s` |
| C3 | R1 | positive | phone writes a characteristic | firmware prints the written value |
| C4 | R3 | negative | move phone out of range after connect | firmware gets disconnect with supervision timeout reason |
| C5 | R1 | negative | host sends an unsupported HCI command (test firmware) | firmware gets "unknown command" status; emulator keeps running |
| C6 | R3 | positive | wall 10 dB | RSSI in phone log 10 dB lower ±2 dB |
| C7 | R2 | positive | phone script reads a characteristic | read value equals firmware value |
| C8 | R4 | negative | example with advertising disabled | `EMU080` `ble device 'sensor' not found within 10 s` |

## Required tests

- `all`

## Done when

- All checks pass; chosen approach in `SUMMARY.md`; docs and CHANGELOG (Y).
