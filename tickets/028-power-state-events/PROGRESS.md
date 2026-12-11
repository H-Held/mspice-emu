# 028 - Progress

Updated: 2026-12-11 21:00 UTC

## State

- Done: message `power` in the codec (DRAFT.md 9.14), `Stop::Power` /
  `PowerEvent` in the adapter interface, endpoint sends `power` only when
  agreed (otherwise dropped, no early stop), holds a change reported after
  the horizon and sends it in a later horizon with `t` unchanged (R4).
  Line protocol `power <t> <domain> <state> <clock_hz|0> [<detail>]`.
  Script statement `power` for the scripted target, which offers `power`.
  Conformance vectors of MSpice copied to `bridge/tests/conformance/`.
- Done: simavr (SLEEP + SMCR: idle, adc_noise_reduction, power_down, ...),
  example `examples/avr/sleep.c`, trace `cli/tests/traces/atmega328p_sleep.power`.
- Done: Renode STM32F4/G0 (WFI sleep, SLEEPDEEP + PWR: stop/standby,
  G0 stop0/stop1/shutdown, RCC core clock), example `examples/stm32/power.c`,
  traces `stm32f4_power.power`, `stm32g0_power.power`.
- Done, not yet built: QEMU patch `0010-cpu-power-states.patch` + hook
  `qemu/hooks/mspice_emu_cpu.c` (WAITI idle / wake active, ESP32-S3 CPU clock
  from SYSCLK_CONF/CPU_PER_CONF writes), ABI function `mspice_emu_power`,
  core command `power <0|1>`, adapter `enable_power` (sent after hello).
- Open: build QEMU, ESP32-S3 example `examples/esp32s3/power` (written,
  needs a working ESP-IDF Python venv), ESP32 trace tests (C3, C10), docs
  (README per emulator), CHANGELOG, SUMMARY, merge origin/dev.
- Light/deep sleep on the ESP32-S3 is not modelled by Espressif QEMU (no
  RTC_CNTL sleep): `esp_light_sleep_start` would hang. C3 can only be met
  with WAITI idle and the clock change.

## Next step

Build QEMU in Docker, build the ESP32-S3 power example, trace test.

## Decisions and assumptions

- 2026-12-11: simavr and Renode always report power changes; the endpoint
  drops them when the engine did not agree `power` (one filter). QEMU
  reports only after `power 1` (WAITI of the FreeRTOS idle task is often).
- The reset state comes from the Rust adapter (`report_first`), not from
  the emulator: the first stop of every run stays unchanged.
- `clock_hz` only on running states (active/run).
- Renode: the WFI hook comes at the next quantum; the WFI time is computed
  from the executed instructions (16 MIPS, 62500 ps each).

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test -p mspice-emu-bridge` | 193 passed, 0 failed |
| `cargo test -p mspice-emu-bridge --test abi` | 7 passed, 0 failed |
| `cargo test -p mspice-emu --test avr` | 27 passed, 0 failed |
| `cargo test -p mspice-emu --test stm32` | power tests pass; 5 older Renode tests hit the 10 s step timeout at host load 50+ on 12 cores (same time with the old `MspiceEndpoint.cs`: 7.1 s vs 8.7 s for 100 ms); rerun when the host is quiet |

## Test changes

- TC-028-1: `MESSAGE_TYPES` 14, scripted target offers `power` (R1).
- TC-028-2: simavr, Renode and QEMU endpoints offer `power` (R1).

## Open problems

- See "Open" above.
