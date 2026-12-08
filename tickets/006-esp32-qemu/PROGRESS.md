# 006 - Progress

Updated: 2026-12-09

## State

QEMU side works end to end for GPIO (blink). Rust adapter, LEDC and UART
examples, ABI test, docs not done yet.

Done:

- `scripts/fetch-esp32.sh`: pinned Espressif QEMU source
  esp-develop-9.2.2-20261109 (SHA-256 = Espressif's published checksum),
  ESP-IDF v6.1.1, xtensa-esp-elf esp-15.2.0_20251204 (the one ESP-IDF
  v6.1.1 pins in `tools/tools.json`, SHA-256 equal).
- `scripts/build-qemu.sh`: fresh unpack, hooks copied, patches applied,
  xtensa-softmmu build (about 2.5 min on 12 cores, ubuntu-24.04 container).
- `bridge/include/mspice_emu.h` (ABI 1), `qemu/hooks/` (bridge core, QEMU
  glue object `mspice-emu`, LEDC model), `qemu/patches/0001` (GPIO matrix
  and outputs, UART TX/RX and `UART_CLK_CONF`, unimp writes, QAPI type),
  `qemu/patches/0002` (system timer drift fix).
- `examples/esp32s3/blink`: ESP-IDF project, flash image 4 MB.

## Measured (blink, -icount shift=2,sleep=off,align=off)

- ROM, bootloader and IDF start: first edge at 215 ms virtual time.
- Before patch 0002: period 1000180 ns (QEMU system timer dropped the part
  of a tick at each update). After: 85 edges at n x 1 ms + 3573000 to
  3634000 ps, levels alternate. Host time 4.3 s for 300 ms.

## Open questions (decisions for Henry, to write)

- EMU015 is taken by emu#005 (emulator internal error). R9 flash image
  error: use EMU018 (free in the 006 range EMU015 to EMU018).
- C9/C10: boot takes about 215 ms virtual time, so edges at 1 to 5 ms are not
  possible. Check 5 edges after boot at n x 1 ms instead.
- CI: Linux job needs QEMU build and ESP-IDF example build (Henry edits
  `.github/`).

## Next step

Rust adapter `bridge/src/qemu.rs` (line protocol like simavr), target entry,
EMU018 image check; then LEDC and UART examples, ABI test, tests.
