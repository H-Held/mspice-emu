# 025 - Wi-Fi on ESP32 and ESP32-S3: station and access point on the simulated medium

- Status: in-progress
- Difficulty: expert (the Wi-Fi MAC is a closed blob; an API-level shim or MAC emulation must be chosen and kept compatible with ESP-IDF)
- Task: none
- Requested by: Henry
- Locked by: DennisPockrandt
- Base: dev
- Branch: ticket/025-esp32-wifi
- Merge into: dev
- Needs: 024 (radio medium on `dev`)
- Related: 026 (ESP-NOW reuses the shim), 028 (TX power states), 021 (`esp32` target)
- Decision: none
- Version impact: Y

## Goal

Firmware that uses Wi-Fi (connect to a router, HTTP, MQTT) shall run in the
simulation, with a simulated router and a host network bridge.

## Requirements

- R1: Firmware built against ESP-IDF with the `esp_wifi` API works unchanged
  at source level: STA connect (WPA2-PSK), AP mode, scan, events
  (`WIFI_EVENT_STA_CONNECTED`, `IP_EVENT_STA_GOT_IP`, disconnect reasons).
- R2: Simulated access point node (config `[[radio.ap]] ssid, psk, channel,
  position`) with DHCP; optional bridge to a host network (TAP or user-mode
  NAT) so firmware reaches a test HTTP server on the host.
- R3: Frames travel over the medium (024): distance, walls and interference
  change RSSI, retries and throughput; disconnect when the signal drops
  below sensitivity.
- R4: Example `examples/esp32s3-wifi-http/`: connects, GETs a page from the
  host test server, prints the body on UART.

## Edge cases and errors

- Wrong PSK: firmware gets the ESP-IDF disconnect reason for auth failure, no emulator error.
- AP out of range: scan returns no result, as on hardware.
- Host bridge unavailable: `EMU070` `wifi host bridge unavailable: <reason>`; radio part still runs.

## Affected areas

- `qemu/` or firmware-side shim component, `bridge/radio`, `examples/esp32s3-wifi-http/`, docs, `CHANGELOG.md`.

## Out of scope

- WPA3, enterprise auth, 5 GHz, Wi-Fi 6 features.

## Decisions and assumptions

- 2026-12-11: Default approach: a shim component that replaces `esp_wifi` with the same API and talks to the emulator through a virtual device; MAC register emulation only if the builder shows it is feasible (assumed, record the choice in `SUMMARY.md`).
- 2026-12-11: EMU070 to EMU079 reserved (assumed).
