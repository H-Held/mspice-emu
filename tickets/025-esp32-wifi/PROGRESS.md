# 025 - Progress

Updated: 2026-12-11 22:25 UTC

## State

Partial (time box): all requirements implemented and tested on this
branch; origin/dev NOT merged (coordinator: do not merge in this session).

Done:

1. `[[radio.ap]]` config (`AccessPoint::parse`), `Medium::set_position`.
2. `bridge/src/wifi/`: messages, 802.11 frames, MAC world, access point
   IPv4 side (ARP, ping, DHCP, user-mode NAT TCP/UDP).
3. Tests `bridge/tests/wifi.rs` (19).
4. QEMU device `mspice-wifi` (`qemu/hooks/mspice_wifi.c`, patch 0012:
   meson + QAPI property `wifi`), ABI `mspice_emu_wifi_tx`/`_rx_handler`,
   core lines `wifi <ps> <hex>`.
5. Qemu adapter runs the world; `serve --radio <file> [--radio-node <id>]`.
6. Shim `examples/components/esp_wifi/`, example
   `examples/esp32s3-wifi-http/` (esp32s3 and esp32, via
   `scripts/build-examples-esp32.sh`), e2e tests `cli/tests/esp32/wifi.rs`.
7. Docs `docs/wifi.md`, `docs/radio.md`, `qemu/README.md`,
   `examples/README.md`, CHANGELOG entry (Y). Draft summary text below.
8. fmt, Docker clippy 1.100, cargo deny: clean.

Open:

9. `git merge origin/dev`. Expected conflicts (seen in a trial merge,
   aborted): CHANGELOG, `bridge/src/error.rs` (emu#022 variants),
   `bridge/src/qemu.rs`, `bridge/src/target.rs` (`StartOptions.module`),
   `bridge/tests/abi.rs`, `bridge/tests/abi/host.c`,
   `qemu/hooks/mspice_emu_core.c`/`.h` (emu#040 uart route/rx lines),
   `cli/src/commands.rs`, `cli/tests/cli.rs` (help; TC-022-1 and TC-025-2
   both add lines), `docs/TEST_CHANGES.md`, `qemu/README.md`,
   `scripts/build-examples-esp32.sh` (emu#022 `mem`, emu#038/040 examples).
   Rebuild QEMU after the merge (patches 0007 to 0009 from dev + 0012).
10. Full tests after merge, rename this file to SUMMARY.md (fill Tests),
    report to main.

## Next step

Step 9.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-11 | Shim component named `esp_wifi` (`examples/components/esp_wifi/`) replaces ESP-IDF's; it compiles IDF's `wifi_default.c`, `wifi_netif.c`, `wifi_default_ap.c` by path and uses IDF's headers and Kconfig | Ticket default. Source-level API and netif glue unchanged, no Wi-Fi blob, no IDF file copied. Spike: only `esp_wifi_*`, `esp_wifi_internal_*`, `WIFI_EVENT`, `g_wifi_osi_funcs` were missing. |
| 2026-12-11 | The 802.11 MAC (scan, auth, assoc, 4-way handshake, ACK/retries, rates, beacon timeout) and the access points run in the bridge (Rust, `bridge/src/wifi/`); the shim only forwards API calls and Ethernet frames | All logic deterministic and testable without QEMU (`bridge/tests/wifi.rs`); the firmware side stays small. |
| 2026-12-11 | No real WPA2 cryptography: EAPOL-Key MIC from an FNV hash of passphrase and nonces, plain data frames | Enough for right/wrong passphrase (R1 edge case); real CCMP would add crypto code without test value. |
| 2026-12-11 | Wrong PSK: access point sends M1 four times 1 s apart, then deauth; station reports reason 15 (`4WAY_HANDSHAKE_TIMEOUT`) | What ESP32 hardware reports for a wrong passphrase. |
| 2026-12-11 | NAT: the access point address is the host's 127.0.0.1, other addresses are themselves; TCP go-back-N with 200 ms RTO, UDP flows idle 30 s | Like slirp's 10.0.2.2; lets the example reach a host test server with a fixed firmware URL. |
| 2026-12-11 | TAP bridge not supported: warning `EMU070 wifi host bridge unavailable: TAP is not supported, use bridge = "nat"`, radio part runs | Ticket edge case; TAP needs root and is not portable. |
| 2026-12-11 | Firmware link: mailbox device `mspice-wifi` at the chip's Wi-Fi MAC address (ESP32 0x3ff73000, ESP32-S3 0x60033000), interrupt source 0, created at run time by `-object mspice-emu,id=mspice,wifi=on` | No change to the machine files of other tickets; patch 0012 only adds the file to `hw/misc/meson.build` and the QAPI property `wifi`. |
| 2026-12-11 | Hook ABI: `mspice_emu_wifi_tx`, `mspice_emu_wifi_rx_handler` added to ABI 1 without a new number; core line `wifi <ps> <hex>` both ways, every firmware message stops the run | Additive, same rule as emu#023/emu#040. |
| 2026-12-11 | One emulator per `serve`; other `[[radio.node]]` entries stay silent. `--radio-node` picks the node, default the only one | Two endpoints on one medium need a shared medium process (not in this ticket). |
| 2026-12-11 | New codes: `EMU071` warning (firmware message not understood), `EMU072` (`--radio` option use) | Inside the reserved EMU070 to EMU079. |

## Rejected approaches

- Real ESP-IDF Wi-Fi blob with a modelled MAC/PHY register set: closed
  hardware interface, large, not deterministic to model.
- MAC in the firmware shim (C): harder to test and to keep deterministic.

## Tests (on this branch, before merge)

| Command | Result (summary line) |
|---|---|
| `cargo test --workspace --release --locked -- --skip speed_medium --skip speed_slow` | all ok |
| `cargo test --release --locked -p mspice-emu --test esp32` | ok. 54 passed (all speed_medium incl. Wi-Fi) |
| `cargo test --release -p mspice-emu --test esp32 wifi::` | 5 passed (47 s) |
| `sh scripts/build-examples-esp32.sh` (container) | all images incl. `wifi_http` for both chips |
| `cargo fmt --all --check`, clippy 1.100 in Docker, `cargo deny check` | clean |

## Test changes

- TC-025-1: `bridge/tests/radio.rs` `config_errors_name_line_and_reason`:
  case `[[radio.ap]]` (unknown table) is now `[[radio.sta]]`; emu#025 R2
  makes `[[radio.ap]]` a known table.
- TC-025-2: `cli/tests/cli.rs` `help_shows_every_command`: help gets two
  lines for `serve --radio` (emu#025 R2).

## Not verified, open points

- Two emulators on one medium through `serve` (ESP32 AP with ESP32 STA):
  only in the library (`World`), not end-to-end.
- Test server port 18080 is fixed in the example firmware; the e2e tests
  need it free.
- Throughput numbers are not compared with hardware.
