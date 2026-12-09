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
