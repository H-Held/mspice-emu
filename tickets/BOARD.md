# Ticket board

Last updated: 2026-12-11. Rules: [README.md](README.md). Only the state on `dev`
counts.

| # | Title | Status | Difficulty | Locked by | Target | Needs |
|---|---|---|---|---|---|---|
| 009 | AVR target: `pwm` message for timer PWM, notice for long edge-only runs | ready | hard | none | dev | emu#005 (done) |
| 010 | Emulator errors as `bye` with the new draft code | blocked | medium | none | dev | MSpice#043, emu#007 (done), emu#008 (done) |
| 012 | Protocol trace: record every message, replay as test | ready | medium | none | dev | none |
| 018 | Prebuilt emulator package for the installer | in-progress | hard | DennisPockrandt | dev | emu#006, emu#007, emu#008 (all done) |
| 019 | RTL on Windows without own build: evaluate two routes | ready | medium | none | dev | emu#008 (done) |
| 020 | ESP32-S3 demo firmware for the product example | ready | easy | none | dev | none (emu#006 done) |
| 021 | [ESP32 (classic) target with QEMU: base, GPIO, LEDC, UART](021-esp32-target/rd.md) | in-progress | hard | DennisPockrandt | dev | none (emu#006 done) |
| 022 | [ESP32 and ESP32-S3 memory: RAM, SRAM, PSRAM, flash sizes and usage report](022-esp32-memory-model/rd.md) | blocked | hard | - | dev | 021 |
| 025 | [Wi-Fi on ESP32 and ESP32-S3: station and access point on the simulated medium](025-esp32-wifi/rd.md) | ready | expert | none | dev | 024 (done) |
| 026 | [ESP-NOW between simulated ESP32 nodes](026-esp32-espnow/rd.md) | blocked | hard | - | dev | 024 (done), 025 |
| 027 | [Bluetooth Low Energy on ESP32 and ESP32-S3: advertising, scan, GATT](027-esp32-ble/rd.md) | ready | expert | none | dev | 024 (done) |
| 028 | [Endpoints send `power` messages: ESP32, ESP32-S3, STM32, AVR](028-power-state-events/rd.md) | blocked | hard | - | dev | MSpice#097 |
| 030 | [simavr bridge keeps every pending input beyond the simavr timer pool](030-simavr-input-timer-pool/rd.md) | in-progress | medium | DennisPockrandt | dev | none |
| 031 | [AVR UART: reserved parity mode gives the same format and frame length](031-avr-uart-reserved-parity/rd.md) | in-progress | easy | DennisPockrandt | dev | none |
| 032 | [Radio: `tune` takes effect at the node's time, not at settle time](032-radio-tune-at-time/rd.md) | in-progress | medium | DennisPockrandt | dev | none |
| 033 | [Radio: a closed node receives nothing more](033-radio-closed-node/rd.md) | in-progress | easy | DennisPockrandt | dev | none |
| 034 | [Radio trace: always valid JSON, lines not lost, frames without receiver documented](034-radio-trace-valid/rd.md) | in-progress | medium | DennisPockrandt | dev | none |
| 035 | [Radio config reader: BOM, strict TOML numbers, inline `radio` table, line numbers](035-radio-config-reader/rd.md) | in-progress | medium | DennisPockrandt | dev | none |
| 036 | [Radio: a microwave carrier on the band edge counts like a frame on the edge](036-radio-band-edge/rd.md) | in-progress | easy | DennisPockrandt | dev | none |
| 037 | [Test value_split_but_completed_in_time_is_accepted fails on slow runners](037-flaky-split-value-test/rd.md) | in-progress | easy | DennisPockrandt | dev | none |
| 038 | [ESP32-S3: GPIO32 to GPIO48 as plain outputs are reported](038-esp32s3-gpio-bank1-outputs/rd.md) | ready | medium | none | dev | none |
| 039 | [After `mspice-emu upload` QEMU ends with EMU010 instead of booting the new firmware](039-upload-hard-reset-boots/rd.md) | ready | medium | none | dev | none |
| 040 | [ESP32-S3: UART1 messages carry the pins of the GPIO matrix routing](040-uart1-pin-routing/rd.md) | ready | medium | none | dev | none |

## Releases

Open release: **0.1.0** ([plan](https://github.com/H-Held/MSpice/blob/dev/docs/RELEASE_0.1.0.md)). Next: 0.2.0
([plan](https://github.com/H-Held/MSpice/blob/dev/docs/RELEASE_0.2.0.md)). Order: cleanup ticket, then open-release
"Must" tickets, then any `ready` ticket.

- 0.1.0 Must: 013, 014, 015, 016, 017, 018. Nice: 012.
- 0.2.0 Must: **020**, 010. Nice: 009, 019.

## Can start now

- 038 to 040: bugs found by the ultrasonic board co-simulation (Lucas, 2026-12-11). All `Needs: none`, can run in parallel; 038 and 040 share the QEMU GPIO patch (merge early).
- 030 to 036: bugs found by cleanup 029 (2026-12-11); 032 to 036 radio
  (before 025, 027 build on it).
- 025, 027: radio medium (024) on `dev` since 2026-12-11.
- 021, 023: Henry's request of 2026-12-11 (ESP32 target, upload).
- 012: protocol trace (Henry, 2026-12-08: early). Cleanup 011 merged
  2026-12-08.
- 013 to 017: bugs found by cleanup 011 (fetch destination, ELF device name,
  sample after event, checkpoint capability, reply timeout).
- 018: prebuilt emulator package (006, 007, 008 merged 2026-12-09). The
  ESP32-S3 ROM is not shipped, it is downloaded at first start (R10, Henry
  2026-12-09).
- 019: RTL on Windows (008 merged 2026-12-09); needs a Windows machine
  (Dennis).
- 009: emu#005 (AVR target with simavr) on `dev` since 2026-12-08.
- 020: demo firmware for the product example (Henry, 2026-12-09). Release
  plan: MSpice `docs/RELEASE_0.1.0.md`.

## Waiting (and why)

- 022: needs 021. 026: needs 025 (024 done 2026-12-11). 028: needs
  MSpice#097 (`power` in the draft on MSpice `dev`) (all Henry, 2026-12-11).
- 010: needs MSpice#043 (draft code for emulator errors) on MSpice `dev`
  (007 and 008 merged 2026-12-09).

## Stale locks

None.

## Open decisions

None. Closed on 2026-12-09:
[006](../decisions/closed/2026-12-09-006-esp32-codes-boot-ci.md),
[007](../decisions/closed/2026-12-09-007-stm32-ci-codes.md),
[008](../decisions/closed/2026-12-09-008-rtl-licence-ci-finish.md).

## Test changes

- TC-005-1 (emu#005, archived): atmega328p no longer `planned`.
- TC-005-2 (emu#005, archived): simavr tests compile only on Linux.
- TC-006-1 (emu#006, archived): esp32s3 no longer `planned`.
- TC-006-2 (emu#006, archived): help names the esp32s3 flash image.
- TC-007-1 (emu#007, archived): STM32 targets no longer `planned`; rtl_verilator
  planned; wider `list-targets` columns.
- TC-007-2 (emu#007, archived): help names ELF for the STM32 targets.
- TC-008-1 (emu#008, archived): `StartOptions` literal gets `..default()`.
- TC-008-2 (emu#008, archived): rtl_verilator available except on Windows; `EMU002`
  checks Windows-only.
- TC-008-3 (emu#008, archived): help names the rtl_verilator options.
- TC-023-1 (emu#023, archived): help names `serve --serial` and `upload`.
- TC-033-1 (emu#033): radio docs sample trace advances `esp2` before
  `close`; same 3 lines expected.
- TC-035-1 (emu#035): 9 radio config value errors name their line.
  Entries stay after archiving.
