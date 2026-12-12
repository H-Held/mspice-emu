# 025 - Summary

- Result: done. `esp32` and `esp32s3` firmware with the unchanged
  `esp_wifi` API joins simulated access points on the radio medium
  (`serve --radio <cosim.toml> [--radio-node <id>]`): scan, open and
  WPA2-PSK station, soft-AP, ESP-IDF events and disconnect reasons, DHCP,
  user-mode NAT to host TCP/UDP. Example `examples/esp32s3-wifi-http/`
  fetches a page from a host server on both chips.
- Merged into: dev (by the main session)
- Version impact: Y
- Last complete progress: `PROGRESS.md` on the ticket branch (`912d699`),
  replaced by this summary.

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
| 2026-12-12 | Merge of `dev` (emu#022, #038 to #040, #044): `Qemu::start(chip, firmware, module, wifi)`; `--module` and `--radio` combine; the `mspice_mem` report watch also sees UART stops of Wi-Fi runs; core keeps `rx` and `wifi` queues, `wifi` after pins and UART bytes of the same time | Both features on one endpoint; no behaviour change for either side. |

## Rejected approaches

- Real ESP-IDF Wi-Fi blob with a modelled MAC/PHY register set: closed
  hardware interface, large, not deterministic to model.
- MAC in the firmware shim (C): harder to test and to keep deterministic.

## Tests

After the merge of `dev` (`2769948`), Linux:

| Command | Result (summary line) |
|---|---|
| `sh scripts/build-qemu.sh` (patches 0001 to 0009, 0011, 0012) | built |
| `sh scripts/build-examples-esp32.sh` (container) | all images, esp32s3 9, esp32 7 |
| `cargo test --workspace --release --locked --no-fail-fast` | 367 passed, 54 failed (see below) |
| `cargo test --release -p mspice-emu --test esp32` | 77 passed (`wifi::` 5), 1 failed (see below) |
| `cargo fmt --all --check`, clippy 1.100 `-D warnings` in Docker | clean |

Failures not from this ticket or the merge: `avr` 26, `stm32` 17, `rtl` 10
(simavr, Renode, Verilator not built here: `EMU008`). `mem_equals_idf_size`:
IDF venv from the container (Python 3.12), host Python 3.14 finds no
`esp_idf_size`; passes in the container.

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
