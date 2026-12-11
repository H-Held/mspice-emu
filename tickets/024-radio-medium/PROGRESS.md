# 024 - Progress

Updated: 2026-12-11 13:40 UTC

## State

Code, tests and docs done: `bridge/src/radio/` (config, physics, medium),
`bridge/tests/radio.rs`, `bridge/tests/radio_docs.rs`, `docs/radio.md`,
`docs/radio-trace.schema.json`. eval C1 to C15 covered.

## Next step

CHANGELOG (X), branch CI, SUMMARY, merge.

## Decisions and assumptions

- 2026-12-11: Library module `mspice_emu_bridge::radio`, no own process yet.
  Reason: no consumer exists before 025; a process wrapper can call the same
  API later. Additive, no protocol change.
- 2026-12-11: `[radio]` parsed by an own TOML subset reader (std only).
  Reason: repo uses only std; the `toml` crate pulls serde and 5+ crates.

- 2026-12-11: No CLI command. Reason: not required by R1 to R6; a new
  command changes the `--help` golden test (test change) and collides with
  parallel tickets 021/023. emu#025 adds the user path.
- 2026-12-11: Frames broadcast; one trace line per frame and receiver
  (`dst`). `send` in R1 has no destination. Nodes hear every channel unless
  `tune`d.
- 2026-12-11: Result final when all horizons passed the frame end
  (conservative sync); receiver gets it at its next `advance`. Delivery late
  by up to one advance window (documented).
- 2026-12-11: Receiver that sends during a frame (half duplex): `collision`.
- 2026-12-11: Random loss from SplitMix64(seed, frame seq, receiver): result
  independent of call order.
- 2026-12-11: Defaults (assumed): sensitivity -90 dBm, SINR threshold 10 dB,
  noise figure 6 dB, node TX 20 dBm, router period 1000 us, microwave 50 Hz
  sweep 2440..2480 MHz, min distance 0.1 m. Wall index in EMU062 from 1.
- 2026-12-11: Extra codes in the reserved range: EMU064 config, EMU065
  unknown node, EMU066 time, EMU067 frame, EMU068 trace write, EMU069 read.
- 2026-12-11: Trace field `t` (ticket name) in ps, plus `seq`, `t_end`,
  `kind`.

## Ideas

- Medium process with own socket for emu#025 (several emulator processes).

## Rejected approaches

- `toml` crate: many new dependencies for one section.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --workspace --release --locked -- --skip speed_medium --skip speed_slow` | all ok; radio 34 passed, radio_docs 9 passed |
| clippy 1.100 Docker | CLIPPY 0 |
| mutation: collision classified as interference | 3 radio tests fail (detected) |

## Test changes

None.

## Open problems
