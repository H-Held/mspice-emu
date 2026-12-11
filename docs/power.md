# Power states (`power`)

emu#028: endpoints report power state changes of the emulated
microcontroller as the protocol message `power` (MSpice
`docs/protocol/DRAFT.md` 9.14). Only when the engine agreed the capability
`power` in `hello`; otherwise no `power` message is sent and a change does
not stop a run.

## Messages

`{"type":"power","t":<ps>,"domain":"cpu","state":<state>,"clock_hz":<hz>,"detail":<text>}`

- `t`: time of the instruction that changed the state, inside the horizon
  of the current `advance`. A change reported by the emulator after the
  horizon is held and sent in a later `advance` with its own `t` (R4).
- The first message of a run is the reset state at `t` 0.
- `clock_hz` only on running states (`active`, `run`): the CPU clock from
  then on. Missing when the clock is not modelled.
- `detail` only where a state has sub-modes.

## Per target

| Target | Emulator | States | `clock_hz` | Source |
|---|---|---|---|---|
| `atmega328p` | simavr | `active`, `idle`, `adc_noise_reduction`, `power_down`, `power_save`, `standby`, `extended_standby` (reserved SM values: `sleep_4`, `sleep_5`) | 16000000 on `active` | `SLEEP` with SMCR.SM |
| `stm32f4` | Renode | `run`, `sleep`, `stop`, `standby` | HCLK from RCC on `run`; missing for HSE | `WFI`, SCR.SLEEPDEEP, PWR_CR.PDDS |
| `stm32g0` | Renode | `run`, `sleep`, `stop` (`detail` `stop0`/`stop1`), `standby`, `shutdown` | HCLK from RCC on `run`; missing for HSE | `WFI`, SCR.SLEEPDEEP, PWR_CR1.LPMS |
| `esp32s3` | QEMU | `active`, `idle` | CPU clock from SYSTEM_SYSCLK_CONF / CPU_PER_CONF on `active` | `WAITI` of core 0 |
| `esp32` | QEMU | `active`, `idle` | missing (no clock model) | `WAITI` of core 0 |
| `scripted` | script | any | script | `power` statements |
| `rtl_verilator` | - | no `power` (no CPU) | - | - |

## Limits

- Timing does not change with the state or the clock: the emulators keep
  their fixed instruction rate (simavr 16 MHz, Renode 16 MIPS, QEMU
  `-icount shift=2`). `clock_hz` reports what the firmware selected.
- simavr: the SE bit of SMCR is ignored (simavr sleeps at every `SLEEP`);
  peripherals keep running in every sleep mode.
- Renode: PWR is not modelled; PWR and RCC values come from the writes of
  the firmware. Renode calls the WFI hook at the next time quantum
  (100 us): the time of the WFI is computed from the executed instructions;
  inputs that wake the CPU in the rest of that quantum act at its end.
- QEMU: Espressif QEMU models no light or deep sleep (RTC_CNTL): firmware
  calling `esp_light_sleep_start` or `esp_deep_sleep_start` hangs or does
  not sleep. Only core 0 (PRO CPU) is reported. The ESP32-S3 clock registers
  keep reading their reset values; the clock is taken from the writes.
- Radio states (`domain` `radio`) are not reported yet.
