# 024 - Summary

- Result: done. Library `mspice_emu_bridge::radio` (`bridge/src/radio/`):
  `[radio]` config reader, channels, path loss, walls, SINR collisions and
  interference, router and microwave interferers, seeded loss, delivery by
  node horizon, JSON-lines trace. Docs `docs/radio.md`, schema
  `docs/radio-trace.schema.json`.
- Merged into: `dev`
- Version impact: X (new subsystem; additive, no protocol or API change)
- Last complete progress: commit `2f77c6c`, `tickets/024-radio-medium/PROGRESS.md`

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-11 | Library, no own process, no protocol message | R1 allows a library; no consumer before 025; a process wrapper can call the same API |
| 2026-12-11 | No CLI command | not in R1 to R6; would change the `--help` golden test and collide with 021/023; 025 adds the user path |
| 2026-12-11 | Own TOML subset reader for `[radio]`, other tables skipped | repo uses std only; `toml` pulls serde and 5+ crates |
| 2026-12-11 | Frames broadcast; one trace line per frame and receiver (`dst`) | `send` in R1 has no destination |
| 2026-12-11 | Nodes hear every channel unless `tune`d | simple default; tuned nodes ignore other channels |
| 2026-12-11 | Result final when all horizons passed the frame end; receiver gets it at its next `advance` | no frame from the future (R4); no later frame can still overlap |
| 2026-12-11 | Receiver that sends during a frame: `collision` | half duplex; no fifth result in R5 |
| 2026-12-11 | Overlap in time counts with full power; band overlap rectangular | frame level model; partial overlap corrupts a frame |
| 2026-12-11 | Random loss = SplitMix64(seed, frame seq, receiver) | same result whatever the call order |
| 2026-12-11 | Defaults: sensitivity -90 dBm, SINR 10 dB, noise figure 6 dB, TX 20 dBm, router period 1000 us, microwave 50 Hz 2440..2480 MHz, min distance 0.1 m | typical ESP32 / oven values (assumed); all configurable |
| 2026-12-11 | EMU064 config, EMU065 unknown node, EMU066 time, EMU067 frame, EMU068 trace write, EMU069 read; wall index from 1 | reserved range EMU060 to EMU069 |
| 2026-12-11 | Trace field `t` in ps as in R5, plus `seq`, `t_end`, `kind` | ticket name kept; units as emu#012 (integer ps) |

## Rejected approaches

- `toml` crate: many new dependencies for one section.
- Thread-local delivery queue during settle: replaced by a returned list.

## Tests

eval C1 to C15: `bridge/tests/radio.rs` (C1 to C12, parser, time, frame
errors) and `bridge/tests/radio_docs.rs` (C9 schema, C13 renamed field,
C14 and C15 link check, docs example parses).

| Command | Result (summary line) |
|---|---|
| `cargo test --workspace --release --locked` | all ok; radio 34 passed, radio_docs 9 passed |
| clippy 1.100 Docker | CLIPPY 0 |
| mutation: collision classified as interference | 3 radio tests fail (detected) |
| CI `ticket/024-radio-medium` | green before merge |

## Test changes

None (new tests only).

## Open points

- MSpice#057 reads the same cosim file: it must skip `[radio]` tables.
- Connection of emulator processes to the medium (process or socket): 025.
