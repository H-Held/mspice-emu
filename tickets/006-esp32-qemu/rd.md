# 006 - E2 ESP32-S3 target with QEMU: base, GPIO, LEDC, UART

- Status: in-progress
- Difficulty: expert (large external build, patches to GPL-2.0 code, C ABI, instruction-based time, ROM and SDK handling)
- Task: E2 (base only; RMT, MCPWM, PCNT, ADC stay in EMU-01 to EMU-04, so E2 stays open)
- Requested by: Henry
- Locked by: DennisPockrandt
- Base: dev
- Branch: ticket/006-esp32-qemu
- Merge into: dev
- Needs: emu#004 (protocol endpoint and child helper merged on dev), emu#002 (hygiene check and `scripts/fetch.sh` merged on dev)
- Related: MSpice SIL-01, emu#005, emu#007
- Decision: none
- Version impact: Y

## Goal

Target `esp32s3` runs real ESP32-S3 firmware in the Espressif QEMU fork. GPIO
output, LEDC PWM and UART go over the protocol. The base (build, ROM, device
hook ABI, time) is the part all later ESP32 peripheral tickets reuse.

## Requirements

- R1: `list-targets` shows `esp32s3` as `available` when QEMU is built.
  `mspice-emu serve --target esp32s3 --firmware <flash image>` starts
  `qemu-system-xtensa` (machine for ESP32-S3) as a child process (emu#004)
  with `-icount`, no network device, no display.
- R2 (build): `scripts/build-qemu.sh` fetches the pinned Espressif QEMU source
  with `scripts/fetch.sh` (SHA-256), applies `qemu/patches/*.patch` and builds
  into `downloads/`. QEMU is not committed and not a submodule `(assumed)`.
  New files in `qemu/` have `SPDX-License-Identifier: GPL-2.0-or-later`.
- R3 (ROM): the ROM image comes from `scripts/fetch-esp32.sh`, pinned and
  hashed, into `downloads/`. It is never committed (even if Apache-2.0,
  `verify`). Missing: `error EMU008: target 'esp32s3' needs 'downloads/<rom>';
  run scripts/fetch-esp32.sh`. The file name is `(assumed, verify)`.
- R4 (hook ABI): QEMU device models report to the bridge through a small C
  ABI in `bridge/include/mspice_emu.h` with `MSPICE_EMU_ABI = 1`. A model with
  another ABI number is refused: `error EMU016: ABI version mismatch: device
  model <m>, bridge <b>`.
- R5 (GPIO): example `blink`: GPIO2 toggled by firmware every 1 ms with the
  system timer. Output changes are `edge` events with virtual time from
  `-icount`. Edges at n x 1000000000 ps within +-10000000 ps (10 us,
  `(assumed)`, measure first; loosening needs Henry's decision).
- R6 (LEDC): example `ledc`: 13 bit, APB 80 MHz, divider 1.953125, duty 4096.
  Frequency 5000 Hz (period 200000000 ps), duty 50 %, reported within one
  timer tick (1 / (80 MHz / 1.953125) = 24414 ps rounded) as `pwm` of the
  draft, or as edges.
- R7 (UART): example `uart_echo`: UART0, 115200 baud 8N1. TX bytes become
  `uart` messages with time stamps, RX bytes from the engine reach the
  firmware. Bit time 1 / 115200 s = 8680556 ps (rounded to ps); expected
  byte times are computed from the exact baud, tolerance +-1 us per byte.
- R8 (images): examples live in `examples/esp32s3/` as source only.
  `scripts/build-examples-esp32.sh` fetches ESP-IDF (pinned tag, Apache-2.0,
  `verify`) into `downloads/` and builds flash images there. No ESP-IDF file,
  ROM or flash image is committed. `mspice-emu-hygiene check .` passes.
- R9: Errors: firmware image not a valid flash image: `error EMU018:
  firmware '<path>' is not a valid ESP32-S3 flash image` (decision
  [2026-12-09-006](../../decisions/closed/2026-12-09-006-esp32-codes-boot-ci.md)
  point 1; `EMU015` is the internal error of emu#005). QEMU exits at
  start: `EMU010` (emu#004). Register write to an unmodelled peripheral: one
  log line `warning EMU017: write to unmodelled register 0x<addr> ignored`.
- R10: QEMU-dependent tests are in `speed_medium`/`speed_slow` modules. Missing
  build or ROM is a failed test, not a skip. Windows and macOS: not run, said
  in `SUMMARY.md`.
- R11: `THIRD_PARTY.md` rows for QEMU (GPL-2.0, per file `verify`), ESP-IDF,
  ROM ELFs. Patch files stay GPL-2.0 compatible: no code from `simavr/`
  (hygiene R7 of emu#002).

## Edge cases and errors

- `advance` to the current time (`until` = `t_acc`): `P0010`, as DRAFT.md
  section 7 (decision 2026-12-09-006 point 3).
- Two events in the same virtual time: one per call, in device order.
- Firmware hangs in a loop without events: `advance` still ends at the
  horizon. Test has a timeout.
- Guest crash (QEMU exits during `advance`): `EMU010` text variant with the
  exit code, no hang, no leftover process.

## Affected areas

- `qemu/` (patches, device models), `bridge/include/mspice_emu.h`,
  `bridge/src/target.rs`, `examples/esp32s3/`, `scripts/build-qemu.sh`,
  `scripts/fetch-esp32.*`, `scripts/build-examples-esp32.sh`,
  `THIRD_PARTY.md`, `docs/PLAN.md`, `CHANGELOG.md`.

## Out of scope

- RMT, MCPWM, PCNT, ADC models (EMU-01 to EMU-04). Wi-Fi, Bluetooth, flash
  encryption, secure boot. Checkpoints (E4). Other ESP32 variants.

## Decisions and assumptions

- 2026-12-03: QEMU time is instruction-based (`-icount`), not cycle-exact like
  simavr. So E2 limits are in microseconds, not CPU cycles. The first
  measured values go into `PROGRESS.md`. (assumed)
- 2026-12-03: pins (QEMU commit, ESP-IDF tag, ROM release, SHA-256) are chosen
  by the worker after download. Do not guess hashes.
- 2026-12-03: PLAN allowed redistributing ROM ELFs. Not done here: AGENTS says
  no ROM that is not clearly redistributable, and Apache-2.0 data next to
  GPL-2.0-only parts needs a legal look first.
