# 024 - Simulated 2.4 GHz radio medium - Eval

## Setup

Commands from `docs/TESTING.md`. Unit tests with synthetic nodes (no firmware).

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1, R2 | positive | 2 nodes 10 m apart, 20 dBm, 0 dBi, channel 6 | RSSI equals free-space value ±0.5 dB; frame `ok` |
| C2 | R2 | negative | same at 10 km | frame `lost` |
| C3 | R2 | positive | wall 10 dB between nodes | RSSI 10 dB lower ±0.1 dB |
| C4 | R3 | negative | two overlapping frames, same channel, equal power | both `collision` |
| C5 | R3 | positive | same, channels 1 and 11 | both `ok` |
| C6 | R3 | negative | router interferer 100 % duty on channel 6 | frames on 6 `interference` |
| C7 | R4 | positive | two runs, same seed | traces byte-identical |
| C8 | R4 | negative | frame sent at t beyond a receiver's horizon | delivered only after the receiver's next `advance` |
| C9 | R5 | positive | trace file | one JSON line per frame with all fields |
| C10 | - | negative | duplicate node id | `EMU060` `duplicate radio node 'n1'` |
| C11 | - | negative | Wi-Fi channel 14 | `EMU061` `invalid channel 14 for wifi` |
| C12 | R1 | negative | node with TX power 40 dBm | config error `EMU063` `tx power 40 dBm out of range -10..30 dBm` |
| C13 | R5 | negative | temp copy of the trace schema with field `rssi` renamed | trace test fails |
| C14 | R6 | positive | link check `docs/radio.md` | all links valid |
| C15 | R6 | negative | temp copy with one broken link | link check fails and names it |

## Required tests

- `all`

## Done when

- All checks pass; docs and CHANGELOG (X).
