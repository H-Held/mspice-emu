# 007 - Progress

Updated: 2026-12-09

## State

Investigation with a prototype (not committed): Renode 1.17.1 portable,
Arm GNU Toolchain 15.2.Rel1, own F4 blink (TIM2 CH1 toggle on PA5, AF1).

Pins (SHA-256 from the release pages):

- Renode `v1.17.1` `renode-1.17.1.linux-portable.tar.gz`
  `ac94177678f0ad8f76f0a95bb1b8ad666b448d9a71545b1a06c80b3a847f8d9c`,
  `renode-1.17.1.windows-portable.zip`
  `226e7f984e9532847733ef3befe11063a225991e6ad7e7c1423d1f59edf2e744`.
- Arm GNU Toolchain `15.2.rel1` x86_64 Linux arm-none-eabi
  `597893282ac8c6ab1a4073977f2362990184599643b4c5ee34870a8215783a16`.

## Findings

- Renode compiles C# at run time (`include @file.cs`); extension methods
  become monitor commands. A GPIO state hook with `cpu.SyncTime()` gives the
  virtual time of a timer-driven edge exact to the ns (`TimeInterval` ticks
  are ns).
- Shipped platforms clock the timers at 10 MHz (F4); own platform files set
  16 MHz HSI (R1).
- Renode's `STM32_Timer` uses ARR ticks as period (`Limit =
  autoReloadValue`), hardware ARR + 1. Blink edges at 499.999, 999.998,
  1499.997 ms instead of 499.999, 999.999, 1499.999 ms: one tick per period
  lost, R2/R3 (+-1 tick per edge) cannot pass. Plan: own timer model in
  `renode/` (GPL-2.0-or-later) for the general purpose timers.
- F4 platform has no ADC; Renode has `STM32_ADC` and `STM32G0_ADC` models
  with sample feeding. G0 platform has no timer-to-pin routing; own platform
  file adds it.

## Plan

1. `renode/`: platform files `stm32f4.repl`, `stm32g0.repl` (using the
   shipped ones, 16 MHz, own timers, routing, ADC), C# endpoint plugin
   (line protocol like the QEMU core over TCP to `mspice-emu`; every stop
   blocks in the emulation thread), own timer model.
2. Rust: targets `stm32f4`/`stm32g0`, adapter on `LineChild` with a TCP
   stream, ELF check (EMU019), Renode version check (EMU020).
3. Examples `examples/stm32/` (own registers, startup, linker script):
   blink, pwm, adc, uart_echo for both chips; scripts.
4. UART bit time and receiver check (EMU022), ADC through `sample`/`value`
   (EMU021). Tests, docs.

## Next step

Plugin core and own timer model, F4 blink end to end.
