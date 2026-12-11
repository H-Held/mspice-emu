# 025 - Progress

Updated: 2026-12-11 21:30 UTC

## State

Done:

1. `[[radio.ap]]` config (`AccessPoint::parse`), `Medium::set_position`.
2. `bridge/src/wifi/`: firmware messages (`msg`), 802.11 frames (`frame`),
   MAC world (`World`: scan, open and WPA2-PSK join, 4-way handshake,
   beacons, beacon timeout, ACK/retries, rate by RSSI, carrier sense),
   access point IPv4 side (`net`: ARP, ping, DHCP, user-mode NAT TCP/UDP).
3. Tests `bridge/tests/wifi.rs` (18).
4. QEMU device `mspice-wifi` (`qemu/hooks/mspice_wifi.c`, patch 0012),
   ABI `mspice_emu_wifi_tx` / `_rx_handler`, core lines `wifi <ps> <hex>`.
   QEMU rebuilt (incremental) with it.
5. Qemu adapter runs the world; `serve --radio <file> [--radio-node <id>]`
   (`EMU072` option errors).

Open:

6. Firmware shim `examples/components/esp_wifi/` (esp_wifi API over the
   device), example `examples/esp32s3-wifi-http/`, end-to-end test.
7. Docs `docs/wifi.md`, `docs/radio.md`, CHANGELOG, SUMMARY.

## Next step

Step 6: firmware shim.

## Decisions and assumptions

- 2026-12-11: shim approach. Project component named `esp_wifi` replaces
  the IDF one; it compiles IDF's `wifi_default.c`, `wifi_netif.c`,
  `wifi_default_ap.c` and uses IDF's headers by path (spike: only
  `esp_wifi_*` API, `esp_wifi_internal_*` and `WIFI_EVENT` missing). No
  blob, no IDF file copied.
- 2026-12-11: MAC runs in the bridge (Rust), not in the firmware: the
  shim only forwards commands and frames; all logic testable without QEMU.
- 2026-12-11: no real WPA2 crypto: the handshake MIC is FNV-1a based,
  data frames are plain. Enough for right/wrong passphrase.
- 2026-12-11: wrong PSK gives reason 15 (4WAY_HANDSHAKE_TIMEOUT), what
  ESP32 hardware reports.
- 2026-12-11: AP address = host loopback for the NAT (like slirp's
  10.0.2.2). TAP not supported: `EMU070` warning, radio part runs.
- 2026-12-11: firmware link is a mailbox device at the chip's Wi-Fi MAC
  address (ESP32 0x3ff73000, ESP32-S3 0x60033000), interrupt source 0,
  added at run time by the `mspice-emu` object (`wifi=on`). Patch 0012
  only adds the file to `hw/misc/meson.build`.
- 2026-12-11: `EMU072` = wrong `--radio` / `--radio-node` use.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test -p mspice-emu-bridge --test wifi` | 18 passed |
| `cargo test -p mspice-emu-bridge --test abi` | 7 passed |
| `cargo test -p mspice-emu --test cli` | 11 passed |
| `cargo test -p mspice-emu-bridge --test radio` | 59 passed |

## Test changes

- TC-025-1: `bridge/tests/radio.rs` `config_errors_name_line_and_reason`:
  case `[[radio.ap]]` (unknown table) is now `[[radio.sta]]`; emu#025 R2
  makes `[[radio.ap]]` a known table.
- TC-025-2: `cli/tests/cli.rs` `help_shows_every_command`: help gets two
  lines for `serve --radio` (emu#025 R2).

## Open problems

None.
