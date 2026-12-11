# 026 - ESP-NOW between simulated ESP32 nodes - Eval

## Setup

Commands from `docs/TESTING.md`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1, R3 | positive | `examples/espnow-pair/` for 1 s | receiver prints counters 0..9 in order |
| C2 | R1 | negative | payload 251 bytes | firmware prints the ESP-IDF argument error code |
| C3 | R2 | positive | unicast in range | send callback success |
| C4 | R2 | negative | unicast to a node out of range | send callback fail, no receive |
| C5 | R1 | negative | unicast to a peer not added | ESP-IDF not-found error |
| C6 | R3 | positive | three nodes, broadcast | both in-range nodes receive, out-of-range node does not |
| C7 | R3 | negative | three nodes, receiver out of range | receiver prints nothing |

## Required tests

- `all`

## Done when

- All checks pass; docs and CHANGELOG (Y).
