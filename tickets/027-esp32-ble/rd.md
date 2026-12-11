# 027 - Bluetooth Low Energy on ESP32 and ESP32-S3: advertising, scan, GATT

- Status: blocked
- Difficulty: expert (BLE controller is a closed blob; HCI-level shim with a simulated controller on the medium)
- Task: none
- Requested by: Henry
- Locked by: none
- Base: dev
- Branch: ticket/027-esp32-ble
- Merge into: dev
- Needs: 024 (radio medium on `dev`)
- Related: 025 (similar shim approach), 028 (radio power states)
- Decision: none
- Version impact: Y

## Goal

BLE firmware (NimBLE or Bluedroid host) shall advertise, scan, connect and
exchange GATT data with other simulated nodes or a simulated phone.

## Requirements

- R1: HCI between the firmware's BLE host stack and a simulated controller
  in the emulator; advertising on channels 37/38/39, scan, connection,
  GATT read, write, notify over the medium (024).
- R2: Simulated central node "phone" in config (`[[radio.ble_central]]`)
  that scans, connects to a named device, reads and writes characteristics
  from a script file (JSON lines).
- R3: Range, walls and interference from the medium change RSSI and
  connection loss (supervision timeout).
- R4: Example `examples/esp32s3-ble-sensor/` (NimBLE): advertises, the
  phone connects and receives 10 notifications.

## Edge cases and errors

- Script names a device that never advertises: phone script ends with `EMU080` `ble device '<name>' not found within <n> s`.
- Unsupported HCI command from the host: HCI status "unknown command" to the firmware, notice in the emulator log, no crash.

## Affected areas

- `qemu/` virtual HCI device, `bridge/radio` BLE link layer model, `examples/esp32s3-ble-sensor/`, docs, `CHANGELOG.md`.

## Out of scope

- Bluetooth Classic, BLE audio, LE Coded PHY, pairing crypto (assumed: Just Works without real keys).

## Decisions and assumptions

- 2026-12-11: HCI-level shim with a link-layer model in the medium (assumed; record the choice in `SUMMARY.md`).
- 2026-12-11: EMU080 to EMU089 reserved (assumed).
