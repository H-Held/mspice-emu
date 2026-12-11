# Radio medium (2.4 GHz)

Simulated air between radio nodes (emu#024). Frame level: no PHY bits, no
modulation. Enough for connection, loss and timing tests. Wi-Fi (emu#025),
ESP-NOW (emu#026) and BLE (emu#027) plug into it.

State: library `mspice_emu_bridge::radio` (`bridge/src/radio/`). Wi-Fi of
`esp32` and `esp32s3` uses it through `serve --radio` (emu#025,
[wifi.md](wifi.md)); no protocol message of its own.

## Config: `[radio]` in the co-simulation file

The co-simulation file is the TOML file of MSpice `--cosim` (MSpice#057).
`RadioConfig::parse(text)` (or `RadioConfig::load(path)`) reads only `[radio]`, `[[radio.node]]`,
`[[radio.wall]]` and `[[radio.interferer]]`. All other tables are skipped;
`[[radio.ap]]` (simulated access points, emu#025) is read by
`AccessPoint::parse`, see [wifi.md](wifi.md).
`Ok(None)` if the file has none of `[radio]`, `[[radio.node]]`,
`[[radio.wall]]`, `[[radio.interferer]]`; any one of them gives
`Ok(Some(..))` with defaults for the rest (emu#035).

```toml
[radio]
seed = 42                  # random frame loss
path_loss_exponent = 2.0   # 2 = free space
sensitivity_dbm = -90      # default for every node
sinr_threshold_db = 10
noise_figure_db = 6
loss_rate = 0.0            # 0..1

[[radio.node]]
id = "esp1"                # endpoint name
position = [0, 0, 1]       # x, y, z in m
tx_power_dbm = 20          # -10..30
antenna_gain_dbi = 0

[[radio.node]]
id = "esp2"
position = [10, 0, 1]
sensitivity_dbm = -85      # overrides [radio]

[[radio.wall]]
from = [5, -5]             # x, y in m; wall over the full height
to = [5, 5]
loss_db = 10

[[radio.interferer]]
kind = "router"
position = [8, 2, 2]
power_dbm = 20             # EIRP
channel = 6                # Wi-Fi 1..13
duty = 0.5                 # on for this part of every period
period_us = 1000

[[radio.interferer]]
kind = "microwave"
position = [2, 4, 1]
power_dbm = 10             # leakage EIRP
mains_hz = 50
sweep_mhz = [2440, 2480]
```

| Table | Key | Type | Default | Range |
|---|---|---|---|---|
| `[radio]` | `seed` | integer | 0 | 0..2^63-1 |
| | `path_loss_exponent` | number | 2.0 | 1..6 |
| | `sensitivity_dbm` | number | -90 | -120..0 |
| | `sinr_threshold_db` | number | 10 | -10..50 |
| | `noise_figure_db` | number | 6 | 0..30 |
| | `loss_rate` | number | 0 | 0..1 |
| `[[radio.node]]` | `id` | string | required | not empty, unique |
| | `position` | 3 numbers | required | -1000000..1000000 m each |
| | `tx_power_dbm` | number | 20 | -10..30 |
| | `antenna_gain_dbi` | number | 0 | -20..20 |
| | `sensitivity_dbm` | number | `[radio]` value | -120..0 |
| `[[radio.wall]]` | `from`, `to` | 2 numbers | required | not equal; -1000000..1000000 m each |
| | `loss_db` | number | required | 0..200 |
| `[[radio.interferer]]` | `kind` | string | required | `router`, `microwave` |
| | `position` | 3 numbers | required | -1000000..1000000 m each |
| | `power_dbm` | number | required | -10..30 |
| router | `channel` | integer | required | Wi-Fi 1..13 |
| | `duty` | number | 1.0 | 0..1 |
| | `period_us` | integer | 1000 | 1.. |
| microwave | `mains_hz` | integer | 50 | 1..1000 |
| | `sweep_mhz` | 2 numbers | [2440, 2480] | 2300..2600, low first |

TOML subset (own reader, std only): one `key = value` per line; strings in
`"..."` with `\"`, `\\`, `\n`, `\t`; integers and floats (with `_` between
digits); arrays of numbers on one line; `#` comments. Unknown keys and
unknown `radio.*` tables are errors. Lines of skipped tables are not
checked; a line inside a skipped multi-line value that looks like a table
header (`[name]`) is read as one.

Reader details (emu#035):

- A UTF-8 BOM at the start of the text is skipped.
- Numbers as TOML 1.0 decimal integers and floats: no leading zeros
  (`01`), digits before and after `.` (`.5`, `1.` are errors), `_` only
  between digits (`1e_0`, `-_0` are errors). Integers in
  -9223372036854775808..9223372036854775807, else `integer <n> out of
  range ...`. Not supported: `inf`, `nan`, hex, octal, binary.
- A root key `radio = { ... }` or `radio.x = ...` (inline table, dotted
  key) is an error: `'radio' as a key is not supported; use [radio]
  tables`. Keys named `radio` inside other tables stay skipped.
- Every value error names its line: `radio config line <n>: <reason>`.
  `RadioConfig::validate` and `Medium::new` (config built in code) give
  `radio config: <reason>`.

## Model

- **Channels.** Wi-Fi 1..13: centre 2407 + 5 n MHz, 20 MHz wide. BLE
  0..39 (link layer index): 37, 38, 39 at 2402, 2426, 2480 MHz; 0..10 at
  2404 + 2 n; 11..36 at 2406 + 2 n; 2 MHz wide. Rectangular bands.
- **RSSI** = TX power + TX gain + RX gain - path loss - walls.
- **Path loss**: free space (Friis) at 1 m plus `10 n log10(d / 1 m)`;
  `n = path_loss_exponent`. Distances below 0.1 m count as 0.1 m.
- **Walls**: line segments in x/y. A path that crosses or touches a wall
  loses its `loss_db`; a path along a wall does not. Height is ignored.
- **Noise**: -174 dBm/Hz + 10 log10(bandwidth) + `noise_figure_db`.
- **Result** per frame and receiver, in this order:
  1. receiver tuned to another channel at any time during the frame: not
     heard, no trace line (see `tune` under [Time](#time));
  2. receiver sent a frame at the same time (half duplex): `collision`;
  3. RSSI below sensitivity: `lost`;
  4. SINR = signal / (noise + other frames + interferers) below
     `sinr_threshold_db`: `collision` if the frames alone push it below,
     else `interference`;
  5. random loss with `loss_rate`: `lost`;
  6. else `ok`.
- **Other frames** count with their full power if they overlap in time,
  times the part of their band that falls into the receiver band
  (adjacent Wi-Fi channels overlap; channels 1, 6, 11 do not).
- **Router**: on from `k * period` for `duty * period`; counts if on at any
  time during the frame; band part as for frames.
- **Microwave oven**: on in the first half of every mains period; a narrow
  carrier sweeps linearly from `sweep_mhz[0]` to `sweep_mhz[1]` during the
  on time. Counts with full power if the carrier is inside the receiver
  band at any time during the frame.
- **Band edge** (all sources: frames, router, microwave): bands are open
  intervals. A source that only touches the receiver band edge does not
  count; inside the band for any positive time it does. Example: BLE 39
  (2479..2481 MHz) and a sweep starting at 2481 MHz: not disturbed
  (emu#036).
- **Random loss**: depends only on `seed`, sender, the sender's own frame
  count and receiver, not on call order (emu#032).

## Time

Every node has a horizon: the time up to which its emulator has run.

- `send(node, channel, t_ps, bytes, rate_bps)`: `t_ps` at or after the
  node's horizon and after the end of its previous frame. Airtime =
  `8 * len / rate_bps`, rounded up to whole ps. PHY overhead (preamble)
  belongs into `bytes` or `rate_bps`.
- `advance(node, until_ps)`: the node has run to `until_ps`. Returns the
  frames it received; also calls the `set_receive` callback.
- A frame is final when every horizon has reached its end: no node can
  still send an overlapping frame. A receiver gets it at its next `advance`,
  never earlier. So delivery is late by up to one advance window; the
  endpoint injects the frame at its current time. Small windows keep this
  short.
- `tune(node, channel)`: receive only on `channel` (`None`: every channel,
  the default). Applies from the node's horizon on, not to the time
  before. A frame counts for a receiver only if the receiver listens on
  the frame's channel during the whole frame: a change inside a frame
  hides it unless both the old and the new tuning include its channel
  (emu#032).
- `set_position(node, position)` (emu#025): moves the node; applies to
  every frame not final yet. Same limits as the config (`EMU064`).
- `close(node)`: the node sends nothing more (horizon = largest time).
  Returns the frames it still received. Close time = its horizon before
  the call. It hears no frame that starts after the close time: no trace
  line, no delivery. A frame that starts at or before it gets its trace
  line; if it is final only after the close, its delivery is dropped (the
  queue never grows). A second `close` returns an empty list. `send`,
  `advance` and `tune` of a closed node: `EMU066` (emu#033).
- Same config, same seed, same calls: byte-identical trace and deliveries.
- Call order between nodes: each node's own calls with the same times give
  the same results, trace order, losses and deliveries, whatever the order
  between nodes. Only `seq` may change: it numbers frames in `send` call
  order over all nodes. Example: n1 and n2 both send at 0; n1 calls first:
  n1's frame is `seq` 1; n2 calls first: n1's frame is `seq` 2. Everything
  else stays the same (emu#032).

## Trace

`Medium::set_trace(writer)`: one JSON line per frame and receiver, written
when the frame is final, ordered by frame end, then sender, then receiver
(both config order; a sender has one frame per end time). Not by `seq`:
that follows the call order (emu#032). Schema:
[radio-trace.schema.json](radio-trace.schema.json).

```json
{"seq":1,"t":0,"t_end":160000000,"src":"n1","dst":"n2","kind":"wifi","channel":6,"len":20,"rssi":-40.18,"result":"ok"}
```

| Field | Meaning |
|---|---|
| `seq` | frame number, from 1 in `send` call order over all nodes |
| `t`, `t_end` | start and end on the air, ps |
| `src`, `dst` | sender and receiver node |
| `kind`, `channel` | `wifi` or `ble`, channel number |
| `len` | bytes |
| `rssi` | dBm, 2 decimals; always a finite number (position limit, emu#034) |
| `result` | `ok`, `lost`, `collision`, `interference` |

- **Receivers only.** One line per frame and node that hears it. A frame
  nobody hears gives no line: a single node, or every other node tuned to
  another channel or closed (emu#034).
- **Write errors.** `EMU068` from the writer: the lines not written whole
  stay in the medium. The next `advance` writes them first, before new
  lines: to the same writer (a line it took in part goes on where it
  stopped), or whole to a new writer given with `set_trace`. No line is
  lost or doubled in the writer that finally takes it. The deliveries of
  that `advance` stay queued for the next one (emu#034).

No wall clock: two runs give identical files. Same style as the protocol
trace of emu#012 (JSON lines, integer ps); a viewer shows both files side by
side by time.

## Errors

| Code | Text |
|---|---|
| `EMU060` | `duplicate radio node '<id>'` |
| `EMU061` | `invalid channel <n> for <wifi or ble>` |
| `EMU062` | `wall <k> has zero length` (k from 1, file order) |
| `EMU063` | `tx power <p> dBm out of range -10..30 dBm` (nodes and interferers) |
| `EMU064` | `radio config line <n>: <reason>` (config text) or `radio config: <reason>` (config built in code) |
| `EMU065` | `unknown radio node '<id>'` |
| `EMU066` | `frame from '<id>' at <t> ps lies before its horizon <h> ps`; `advance of '<id>' to <t> ps goes back from <h> ps`; `radio node '<id>' is closed` (`send`, `advance`, `tune` after `close`) |
| `EMU067` | `frame from '<id>' at <t> ps: <reason>` (no bytes, rate 0, overlaps its previous frame, ends after the largest time) |
| `EMU068` | `cannot write radio trace: <reason>` (lines kept, see [Trace](#trace)) |
| `EMU069` | `cannot read '<path>': <reason>` (`RadioConfig::load`) |

## Limits

- No multipath, fading, shadowing or antenna patterns; walls only in x/y.
- No capture effect beyond SINR; partial overlap counts as full overlap.
- Sensitivity does not depend on the rate.
- Tests: [bridge/tests/radio.rs](../bridge/tests/radio.rs),
  [bridge/tests/radio_docs.rs](../bridge/tests/radio_docs.rs).
