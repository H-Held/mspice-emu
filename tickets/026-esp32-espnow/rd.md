# 026 - ESP-NOW between simulated ESP32 nodes

- Status: blocked
- Difficulty: hard (vendor action frames over the medium; send callbacks and encryption flags must match ESP-IDF behaviour)
- Task: none
- Requested by: Henry
- Locked by: none
- Base: dev
- Branch: ticket/026-esp32-espnow
- Merge into: dev
- Needs: 024 (radio medium on `dev`), 025 (Wi-Fi shim on `dev`)
- Related: 028
- Decision: none
- Version impact: Y

## Goal

Several ESP32 boards talking ESP-NOW (sensor nodes, remote controls) shall
be testable in one simulation, including range and packet loss.

## Requirements

- R1: `esp_now_init`, `esp_now_add_peer`, `esp_now_send`, receive and send
  callbacks work at source level; broadcast and unicast; payload up to 250
  bytes.
- R2: Send callback status follows the medium: success only when the
  unicast frame was received (ACK), fail on loss.
- R3: Example `examples/espnow-pair/`: two nodes, one sends a counter every
  100 ms, the other prints it; test with three nodes and one out of range.

## Edge cases and errors

- Payload > 250 bytes: firmware gets the ESP-IDF error code for argument errors, no emulator error.
- Peer not added: unicast send returns the ESP-IDF "not found" error.

## Affected areas

- Wi-Fi shim of 025, `bridge/radio`, `examples/espnow-pair/`, docs, `CHANGELOG.md`.

## Out of scope

- ESP-NOW encryption keys beyond flag handling (assumed: frames marked encrypted, no crypto simulated).

## Decisions and assumptions

- 2026-12-11: No real crypto; encrypted flag carried and checked for peer match (assumed).
