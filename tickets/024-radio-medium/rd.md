# 024 - Simulated 2.4 GHz radio medium between endpoints

- Status: in-progress
- Difficulty: expert (shared medium across several emulator processes, deterministic time, packet loss and interference model)
- Task: none
- Requested by: Henry
- Locked by: DennisPockrandt
- Base: dev
- Branch: ticket/024-radio-medium
- Merge into: dev
- Needs: none
- Related: 025 (Wi-Fi), 026 (ESP-NOW), 027 (BLE), MSpice#104 (router interference source), 028 (radio power states)
- Decision: none
- Version impact: X

## Goal

Wi-Fi, ESP-NOW and Bluetooth need a common place where frames travel
between simulated devices. This ticket builds that medium once; the three
protocols plug into it.

## Requirements

- R1: Medium process or library `radio-medium` with nodes (endpoint id,
  position x/y/z in m, TX power dBm, antenna gain dBi), channels (2.4 GHz
  Wi-Fi 1..13, BLE 0..39) and a frame API: `send(node, channel, t_ps,
  bytes, rate)` and `receive` callbacks with RSSI.
- R2: Path loss: free space plus configurable exponent and wall loss
  (`[[radio.wall]]` line segments with dB); RSSI below sensitivity: frame
  lost.
- R3: Collisions and interference: overlapping frames on the same or
  adjacent channel lose by SINR threshold; external interferers (config:
  router with duty cycle and channel, microwave oven sweep) add noise;
  seeded random loss rate.
- R4: Time: frames are delivered in simulated time consistent with each
  endpoint's `advance` horizon (no frame from the future); runs with the
  same seed are bit-identical.
- R5: Trace: every frame as a JSON line (`t`, src, dst, channel, len,
  rssi, result `ok|lost|collision|interference`), viewable in the protocol
  trace of emu#012.
- R6: Config `[radio]` in the co-simulation file, documented in `docs/radio.md`.

## Edge cases and errors

- Two nodes with the same id: `EMU060` `duplicate radio node '<id>'`.
- Channel outside the range: `EMU061` `invalid channel <n> for <kind>`.
- Wall with zero length: config error `EMU062` `wall <k> has zero length`.
- TX power outside −10..30 dBm: `EMU063` `tx power <p> dBm out of range -10..30 dBm`.

## Affected areas

- New crate or module `radio` in `bridge/`, `cli/` config, `docs/radio.md`, `CHANGELOG.md`.

## Out of scope

- Protocol stacks (025–027). Full PHY bit simulation.

## Decisions and assumptions

- 2026-12-11: Frame-level medium (no PHY bits); enough for connection, loss and timing tests (assumed).
- 2026-12-11: Version impact X (new subsystem).
- 2026-12-11: EMU060 to EMU069 reserved (assumed).
