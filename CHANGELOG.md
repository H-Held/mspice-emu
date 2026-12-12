# Changelog

Style: Keep a Changelog. Every entry ends with its version impact: `(X)`, `(Y)`
or `(Z)`. Rules: [docs/WORKFLOW.md](docs/WORKFLOW.md#versions).

## [Unreleased]

### Added

- Shared agent workflow, product plan, ticket and decision system. (Z)
- Rust workspace: target list, adapter interface, scripted test
  microcontroller, `mspice-emu list-targets` and `demo`. (Y)
- Licence hygiene check `mspice-emu-hygiene` (HYG001 to HYG009) in every
  `cargo test`; `scripts/fetch.sh` and `scripts/fetch.ps1` for downloads with
  pinned SHA-256; external programs table in `THIRD_PARTY.md`. (Z)
- `mspice-emu --version --json` (name, version, protocol range) and README
  compatibility table, checked by tests. (Y)
- `mspice-emu serve`: endpoint of the draft protocol 0 (MSpice
  `docs/protocol/DRAFT.md`) for the scripted target over TCP, Unix socket or
  Windows named pipe, CBOR or JSON lines; child process helper (`EMU008` to
  `EMU010`); `EMU027` for a connection closed without `bye`. (Y)
- Target `atmega328p` (ATmega328P, Arduino Uno) in simavr 1.7: bridge
  program `simavr/bridge.c` (GPL-3.0-or-later), `serve --firmware` (HEX or
  ELF), GPIO edges, UART (`uart`), ADC (`sample`/`value`, endpoint state
  `running`), inputs; `scripts/fetch-avr.sh`, `scripts/build-examples-avr.sh`,
  example firmware in `examples/avr/`; `list-targets` status `not built`;
  `EMU011` to `EMU015`. (Y)
- Target `esp32s3` (ESP32-S3) in Espressif QEMU 9.2.2 with patches and device
  hooks in `qemu/` (GPL-2.0-or-later): hook ABI `bridge/include/mspice_emu.h`,
  GPIO edges, LEDC as `pwm` (or edges without agreed `pwm`), UART with bit
  time, inputs; deterministic core turns under `-icount`;
  `scripts/fetch-esp32.sh`, `scripts/build-qemu.sh`,
  `scripts/build-examples-esp32.sh`, ESP-IDF examples in `examples/esp32s3/`;
  `EMU016` to `EMU018`, `EMU010` also during the run. (Y)
- Target `esp32` (ESP32) in the same QEMU: patch `0006` and hooks
  `qemu/hooks/mspice_esp32_ledc.c` (high and low speed LEDC as `pwm`),
  `qemu/hooks/mspice_esp32_uart.c` (UART0 to UART2 with bit time); pins
  GPIO0 to GPIO39 as in ESP-IDF, `out` on input-only GPIO34 to GPIO39 is
  `P0010`; ROM images by `scripts/fetch-esp32-rom.sh` (pinned SHA-256,
  never committed or shipped); examples in `examples/esp32/`; the QEMU
  bridge queues up to 1024 UART TX bytes (was 256). (Y)
- Targets `stm32f4` (STM32F407) and `stm32g0` (STM32G071) in Renode 1.17.1:
  own platform files, timer, ADC and USART models and a TCP endpoint in
  `renode/` (GPL-2.0-or-later), `serve --firmware` (ARM ELF), GPIO and timer
  edges, ADC (`sample`/`value`), UART with line time, inputs;
  `scripts/fetch-stm32.sh`/`.ps1`, `scripts/build-examples-stm32.sh`,
  examples with own register header, startup and linker scripts in
  `examples/stm32/`; `EMU019` to `EMU022`, `EMU017` for unmodelled STM32
  registers. `rtl_verilator` (emu#008) listed as planned; `list-targets`
  columns as wide as their entries. (Y)
- Target `rtl_verilator` (RTL design in Verilator 5.054, Linux; `planned` on
  Windows and macOS):
  `serve --design <file.v> --pins <file> --clock-hz <n>`, pins file with
  `in`, `out` and `clock` lines, driver program `fpga/driver.cpp`
  (GPL-2.0-or-later) built per design into `downloads/rtl-cache/`, clock
  driven in whole ps, inputs at the next clock edge; examples
  `examples/rtl/blink.v` and `echo.v`; `scripts/fetch-verilator.sh`;
  `EMU023` to `EMU026`. (Y)
- Simulated 2.4 GHz radio medium, library `mspice_emu_bridge::radio`
  (emu#024): `[radio]` config in the co-simulation file (nodes, walls,
  router and microwave interferers), Wi-Fi 1..13 and BLE 0..39 channels,
  log-distance path loss with walls, SINR collisions and interference,
  seeded random loss, delivery by node horizon, JSON-lines trace with schema;
  `docs/radio.md`; `EMU060` to `EMU069`. (X)
- `esp32s3` upload simulation (emu#023): pin `EN` and strapping inputs
  (`GPIO0`, `GPIO3`, `GPIO45`, `GPIO46`; ROM download mode), QEMU patch
  0005, line command `input`; `serve --serial` (USB-UART bridge with pins
  `DTR`, `RTS`); `mspice-emu upload <image> --port <address> [--baud <n>]`
  (ESP ROM bootloader protocol in simulated time, MD5 check, hard reset);
  example `examples/esp32s3-upload/`; `EMU050` to `EMU055`. Power-on boot
  mode is now `0x8` (GPIO0 pull-up), flash writes stay in the run. (Y)
- ESP32 and ESP32-S3 memory (emu#022): module table
  `bridge/data/esp32-modules.txt`, `mspice-emu modules [--json]`;
  `serve --module <name>` runs QEMU with the module's flash (image padded)
  and PSRAM size (quad or octal); `mspice-emu mem <elf> --module <name>`
  reports used and free bytes per region as `idf.py size` and the app
  partition; runtime report (heap and main stack high-water marks) from the
  ESP-IDF component `examples/components/mspice_mem` with
  `serve --module` or `--mem-report <file>`; example `mem`;
  `docs/memory.md`; `EMU040` to `EMU044`. (Y)
- Wi-Fi for `esp32` and `esp32s3` on the radio medium (emu#025):
  `serve --radio <cosim.toml> [--radio-node <id>]`, simulated access points
  `[[radio.ap]]` (open or WPA2-PSK, DHCP, ARP, ping, user-mode NAT for TCP
  and UDP), 802.11 MAC in the bridge (scan, join, 4-way handshake, ACK and
  retries, rate by RSSI, beacon timeout, ESP-IDF disconnect reasons);
  `esp_wifi` shim component `examples/components/esp_wifi/` over the QEMU
  device `mspice-wifi` (patch 0012, line `wifi <ps> <hex>`, hook ABI
  `mspice_emu_wifi_tx`); example `examples/esp32s3-wifi-http/`;
  `Medium::set_position`; `docs/wifi.md`; `EMU070` to `EMU072`. (Y)

### Changed

- Cleanup after emu#013 to 024 (emu#029): simavr bridge decodes `UCSR0C`
  once, test helpers in the AVR and fetch tests; no behaviour change. Review
  report `docs/reviews/2026-12-11-029-cleanup.md`, bug tickets 030 to 036.
  (Z)

### Fixed

- simavr bridge: pending UART bytes and input levels wait in one queue per
  kind with one simavr timer each; up to 4096 of each reach the firmware
  (before: inputs beyond the 64 simavr timers were lost and the firmware's
  peripherals stalled) (emu#030). (Z)
- simavr bridge: reserved UART parity mode `UPM0 = 01` counts no parity bit
  in the frame length either, as the format `N` says (emu#031). (Z)
- Test `value_split_but_completed_in_time_is_accepted`: `T_REPLY` 800 ms so a
  runner that is not scheduled for 110 ms does not fail it; same checks
  (emu#037, TC-037-1). (Z)
- `scripts/fetch.sh`: a destination ending in `/` gives `FETCH003` as in
  `fetch.ps1` (emu#013). (Z)
- simavr bridge: the ELF device name is read only inside its section; no NUL
  gives `EMU011` (emu#014). (Z)
- Endpoint: a `sample` that follows output events in the same advance is
  sent after them; the run goes on after the `value` (emu#015). (Z)
- Session: `T_REPLY` also runs while a frame is partial; a reply completed
  after it gives `P0006` (DRAFT.md 3.3, emu#017). (Z)
- Endpoint: `Endpoint::new` returns a `Result` and rejects the capability
  `checkpoint` with `EMU029` until an adapter implements it (emu#016,
  decision 2026-12-11-016). (Z)
- Radio: `tune` applies from the node's horizon; a frame needs the channel
  for its whole time on the air. Results, trace order, losses and
  deliveries no longer depend on the call order between nodes; only `seq`
  follows the `send` call order (emu#032). (Z)
- Radio: a closed node hears no frame that starts after its close time and
  its queue no longer grows; `send`, `advance` and `tune` of a closed node
  give `EMU066` `radio node '<id>' is closed`; a second `close` returns an
  empty list (emu#033). (Z)
- Radio trace: positions are limited to +-1000000 m (`EMU064`, with the
  line in config text), so `rssi` is always a number; lines not written
  because of `EMU068` are kept and written at the next `advance` (same or
  new writer); docs say that a frame nobody hears gives no line (emu#034).
  (Z)
- Radio config reader: a leading UTF-8 BOM is skipped; numbers follow TOML
  (`.5`, `1.`, `01`, `1e_0`, `-_0` give `EMU064`; integers beyond i64 say
  so); a root key `radio = { ... }` or `radio.x` gives `EMU064`; every value
  error in config text names its line; docs say when `parse` gives `None`
  (emu#035). (Z)
- Radio: a microwave carrier that only touches the receiver band edge no
  longer counts, as for frames and routers (emu#036). (Z)
- simavr adapter: UART input bytes are spaced by the frame length of their
  format from the whole grammar (start, 5 to 9 data bits, parity for `E`
  and `O`, 1 or 2 stop bits), as `uart_bits_per_frame` of the bridge
  program; a format outside it is `EMU015`, never a guessed 11 bits
  (emu#041). (Z)
- simavr bridge: simavr 1.7 counts a parity bit in every UART frame; the
  bridge program now sets simavr's frame time to the real one (from
  `UCSR0C`) before each RX and TX byte, so back-to-back 8N1 input keeps
  pace (before: 474 of 1000 bytes at 115200 baud lost without an error).
  RXC comes 1 frame after the start bit (was 11 bit times for 8N1). A byte
  that does not fit into simavr's RX FIFO gives the warning `EMU033`
  (emu#042). (Z)
- ESP32-S3: GPIO32 to GPIO48 as plain outputs give `edge` messages;
  `GPIO_OUT1`, `GPIO_ENABLE1` (W1TS/W1TC) and `GPIO_IN1` are modelled and
  cleared by EN low; a write to the missing GPIO22 to GPIO25 no longer ends
  the session (QEMU patch 0007, example `gpio_bank1`, emu#038). (Z)
- ESP32-S3: UART0 and UART1 follow the GPIO matrix: `uart` messages carry
  the routed TX pins (default pins when not routed), `uart` input on a pin
  reaches the UART whose RXD takes from it, rerouting applies from the next
  byte, bytes on a pin no UART listens on give `EMU013` once per pin (hook
  `mspice_emu_uart_route`, QEMU patch 0008, example `uart_route`,
  emu#040). (Z)
- `esp32s3`: after `mspice-emu upload` the new firmware boots in the same
  run also when the old firmware ran from the flash before; the cache's
  flash mirror is refreshed so QEMU drops the old translated code (patch
  `0009`; before: panic loop, `EMU010`) (emu#039). (Z)
- ESP32: a write to the missing GPIO24, GPIO28 to GPIO31 (`GPIO_OUT`,
  `GPIO_ENABLE`, W1TS/W1TC) no longer ends the session; only real pins
  report (QEMU patch 0011, example `missing_pins`, emu#044). (Z)
