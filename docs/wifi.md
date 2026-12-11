# Wi-Fi (ESP32, ESP32-S3)

Station and soft-AP of `esp32` and `esp32s3` on the simulated radio medium
([radio.md](radio.md)), emu#025. The firmware keeps the ESP-IDF `esp_wifi`
API; the 802.11 MAC, the access points and their IPv4 side run in the
bridge (`bridge/src/wifi/`).

## Use

```sh
mspice-emu serve --target esp32s3 --firmware wifi_http.bin \
    --radio examples/esp32s3-wifi-http/cosim.toml [--radio-node board]
```

- `--radio <file>`: co-simulation file with `[radio]`, `[[radio.node]]`,
  `[[radio.wall]]`, `[[radio.interferer]]` and `[[radio.ap]]`.
- `--radio-node <id>`: the `[[radio.node]]` of this endpoint. Default: the
  only one; with more nodes it is required. Other nodes stay silent (each
  `serve` runs one emulator).
- Without `--radio` the firmware has no Wi-Fi device: `esp_wifi_init`
  returns `ESP_ERR_NOT_FOUND`.

Firmware: build the ESP-IDF project with the shim component
`examples/components/esp_wifi/` (`EXTRA_COMPONENT_DIRS`, see
[examples/esp32s3-wifi-http/CMakeLists.txt](../examples/esp32s3-wifi-http/CMakeLists.txt)).
It replaces ESP-IDF's `esp_wifi` (same name) and uses ESP-IDF's netif glue
(`wifi_default.c`, `wifi_netif.c`) unchanged: `esp_netif`, lwIP, DHCP
client, `IP_EVENT_STA_GOT_IP`, sockets and `esp_http_client` work as on
hardware. No Wi-Fi blob, no PHY calibration.

## Access point: `[[radio.ap]]`

```toml
[[radio.ap]]
id = "ap1"              # radio node id, default ap<k> (k from 1)
ssid = "mspice-lab"     # 1 to 32 bytes, required
psk = "emulated-psk"    # 8 to 63 printable ASCII; missing or "": open
channel = 6             # Wi-Fi 1..13, required
position = [0, 0, 2]    # m, required
tx_power_dbm = 20       # -10..30, default 20
antenna_gain_dbi = 0
sensitivity_dbm = -85   # default: [radio] value
bridge = "nat"          # none (default), nat or tap
address = "192.168.4.1" # its /24 network; DHCP gives .100 to .199
```

Every access point is also a radio node (walls, interferers and distance
apply to it). The access point answers ARP and ping, runs DHCP (lease
7200 s, /24, gateway = its address, no DNS server) and with `bridge = "nat"` forwards
TCP and UDP to host sockets: the access point's own address is the host's
`127.0.0.1`, other addresses are themselves. `bridge = "tap"` is not
supported: warning `EMU070 wifi host bridge unavailable: TAP is not
supported, use bridge = "nat"` on stderr, the radio part still runs.

## Supported esp_wifi API

`esp_wifi_init`, `deinit`, `set_mode`, `get_mode`, `start`, `stop`,
`restore`, `connect`, `disconnect`, `set_config`, `get_config`,
`scan_start` (blocking or not), `scan_stop`, `scan_get_ap_num`,
`scan_get_ap_records`, `scan_get_ap_record`, `clear_ap_list`,
`sta_get_ap_info`, `sta_get_rssi`, `deauth_sta`, `ap_get_sta_list`,
`get_mac`, `set_mac`. Accepted without effect: `set_ps`, `get_ps`,
`set_storage`, `set_bandwidth`, `set_protocol`, `set_country_code`,
`set_max_tx_power`. Others: link error.

Events: `WIFI_EVENT_STA_START`, `STA_STOP`, `STA_CONNECTED`,
`STA_DISCONNECTED` (reason, RSSI), `SCAN_DONE`, `AP_START`, `AP_STOP`,
`AP_STACONNECTED`, `AP_STADISCONNECTED`; `IP_EVENT_STA_GOT_IP` from
ESP-IDF's DHCP client.

Disconnect reasons (`wifi_err_reason_t`):

| Reason | When |
|---|---|
| 15 `4WAY_HANDSHAKE_TIMEOUT` | wrong passphrase: the access point sends message 1 four times, 1 s apart, then deauthenticates (3 to 6 s after `connect`) |
| 201 `NO_AP_FOUND` | no access point with the SSID heard on the channel(s) (out of range, behind walls) |
| 210 `NO_AP_FOUND_W_COMPATIBLE_SECURITY` | WPA2 network, but no password set |
| 200 `BEACON_TIMEOUT` | no beacon for 6 s while connected (moved out of range) |
| 2 `AUTH_EXPIRE`, 203 `ASSOC_FAIL` | no answer to authentication or association, 3 tries 200 ms apart |
| 204 `HANDSHAKE_TIMEOUT` | handshake not finished within 10 s |
| 5 `ASSOC_TOOMANY` | the access point is full (`max_connection`) |
| 8 `ASSOC_LEAVE` | `esp_wifi_disconnect` |
| 3 `AUTH_LEAVE` | the soft-AP or a simulated access point stops |

## Model

- Frames: beacons every 102.4 ms (1 Mbit/s), probe request and response,
  authentication (open system), association, WPA2 4-way handshake
  (EAPOL-Key frames, MIC from the passphrase), data with LLC/SNAP. ACK
  after SIFS, up to 7 attempts, contention window 15 to 1023 slots,
  carrier sense at -82 dBm, duplicate filter by sequence number.
- Rate by link margin over sensitivity: 54, 36, 24, 12, 6 Mbit/s at 30,
  25, 20, 15, 10 dB, else 1 Mbit/s. Distance, walls and interference so
  change RSSI, retries and throughput.
- Scan: every channel 1 to 13 (or the one given) for the dwell time
  (`scan_time.active.max`, default 120 ms); results sorted by RSSI.
- No real cryptography: the handshake shows right or wrong passphrase,
  data frames are not encrypted.
- Time: the bridge stops QEMU at every time the radio needs (frame ends,
  timeouts) and gives frames to the firmware at their time. Runs are
  deterministic: same files, same seed, same `advance` calls, same output.

## Firmware link (mspice-wifi device)

Mailbox device at the Wi-Fi MAC address of the chip (ESP32 `0x3ff73000`,
ESP32-S3 `0x60033000`), interrupt source 0 (`ETS_WIFI_MAC_INTR_SOURCE`),
added by `-object mspice-emu,id=mspice,wifi=on` (QEMU patch 0012).
Registers: [qemu/hooks/mspice_wifi.h](../qemu/hooks/mspice_wifi.h).
Messages (binary, little endian): [bridge/src/wifi/msg.rs](../bridge/src/wifi/msg.rs);
on the QEMU line protocol `wifi <ps> <hex>` both ways.

## Errors and warnings

| Code | Text |
|---|---|
| `EMU064` | `radio config line <n>: <reason>` (also `[[radio.ap]]` keys) |
| `EMU065` | `unknown radio node '<id>'` (`--radio-node`) |
| `EMU069` | `cannot read '<path>': <reason>` (`--radio`) |
| `EMU070` | warning `wifi host bridge unavailable: <reason>` |
| `EMU071` | warning `wifi message from '<id>' not understood: <hex>` |
| `EMU072` | `'--radio-node' needs '--radio <file>'`; `'<path>' has <n> radio nodes; choose one with '--radio-node <id>'` |

`EMU073` to `EMU079`: reserved.

## Limits

- One emulator per `serve`: two ESP32 talking to each other need two
  endpoints on one medium, which `serve` does not offer yet (the library
  `World` does, see `bridge/tests/wifi.rs`).
- No WPA3, WEP, enterprise, 802.11n aggregation, power save, roaming,
  ESP-NOW (emu#026), promiscuous mode.
- NAT: no ICMP to the host, no inbound connections; TCP window 8 segments.
- Tests: [bridge/tests/wifi.rs](../bridge/tests/wifi.rs),
  [cli/tests/esp32/wifi.rs](../cli/tests/esp32/wifi.rs).
