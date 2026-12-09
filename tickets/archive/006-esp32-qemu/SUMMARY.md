# 006 - Summary

- Result: done. Target `esp32s3` (ESP32-S3) with Espressif QEMU: boot of
  ESP-IDF images, GPIO edges, LEDC as `pwm` (or edges), UART both ways,
  instruction-based time (`-icount`), EMU010, EMU016 to EMU018, EMU027.
  RMT, MCPWM, PCNT, ADC stay in EMU-01 to EMU-04 (E2 stays open).
- Merged into: `dev`
- Version impact: Y
- Last complete progress: `PROGRESS.md` on the ticket branch (`8091890`),
  replaced by this summary.

## Result

- Scripts: `fetch-esp32.sh` (ESP-IDF v6.1.1, xtensa-esp-elf
  esp-15.2.0_20251204), `build-qemu.sh` (QEMU esp-develop-9.2.2-20261109,
  pinned), `build-examples-esp32.sh` (Python packages pinned).
- C ABI `bridge/include/mspice_emu.h` (ABI 1); `qemu/hooks/`; patches 0001
  (GPIO, UART, unimp, LEDC, QAPI), 0002 (system timer drift), 0003 (RMT
  above the catch-all, EMU017), 0004 (fixed core turns).
- Rust: `line_child.rs` (line protocol shared with simavr), `qemu.rs`
  (flash image check EMU018, `-no-reboot`), `Stop::Pwm`, endpoint `pwm`.
- Examples `blink`, `ledc`, `uart_echo`, `idle`, `panic`.

## Decisions

- 2026-12-09, decision
  [2026-12-09-006](../../../decisions/closed/2026-12-09-006-esp32-codes-boot-ci.md)
  (Henry): codes 1A, 2A, 3A, 5A as built; CI in the shared job `emulators`
  (Henry committed it on `dev`, `7aa3b86`).
- Patch 0004: under `-icount` the core turns ended at every timer deadline,
  so the guest ran differently per `advance` step size. Turns now end at
  fixed multiples of 1000 instructions. Same events for every step size.
- `-no-reboot`: a guest panic is EMU010, not a silent restart.

## Rejected approaches

- Unimp devices through `create_unimplemented_device`: priority -1000, below
  the catch-all `esp32s3.iomem`, never saw an access (patch 0003 instead).

## Tests

| Command | Result |
|---|---|
| `cargo test --workspace --release --locked` (Linux, all emulators built) | 136 passed |
| `cargo fmt --all --check`; clippy Linux and `--target x86_64-pc-windows-gnu` | pass |
| Negative: without patch 0004 `events_do_not_depend_on_the_step_size` fails; `LEDC_PERIOD` 201 us: both LEDC tests fail; without the build all 14 QEMU tests fail | as expected |

CI run 48306506244 (`e6c1063`, `dev` merged in): all jobs success
(ubuntu-24.04, macos-15, windows-2025, dependencies and licences, job
`emulators` with the 14 ESP32 `speed_medium` tests on a cold cache).

Measured: boot about 41 ms virtual; `blink` edges 3.573 to 3.634 us after
the whole ms; LEDC period exact; UART bit time 870 ps per byte off 1/115200 s.

## Test changes

- TC-006-1: esp32s3 no longer `planned`.
- TC-006-2: help names the esp32s3 flash image.
- `bridge/tests/abi.rs` (own test, not on `dev` before): broken pipe ignored
  in the helper; assertions unchanged.

## Open points

- E2 rest (RMT, MCPWM, PCNT, ADC): EMU-01 to EMU-04.
- 018 (prebuilt package) waits for 007 and 008.
