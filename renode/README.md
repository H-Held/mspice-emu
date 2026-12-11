# renode

Renode side of the targets `stm32f4` and `stm32g0` (emu#007). All files are
own work (GPL-2.0-or-later). Renode's shipped platforms are used by name
(`using "platforms/cpus/..."`), never copied.

| File | Content |
|---|---|
| `stm32f4.repl`, `stm32g0.repl` | Shipped platform plus: 16 MHz, own models in place of TIM2 to TIM5 (F4) or TIM2, TIM3 (G0), USART1, USART2 and the ADC; timer outputs on their alternate function pins |
| `Stm32Timer.cs` | General purpose timer, up-counting, ARR + 1 ticks per period, output compare and PWM modes, exact event times |
| `Stm32Adc.cs` | 12-bit ADC (F4 ADC1, G0 ADC), single channel, sampled through mspice-emu |
| `Stm32Usart.cs` | USART with line time (TXE, TC), frames reported at their start bit |
| `MspiceEndpoint.cs` | Endpoint: connects to mspice-emu over TCP, line protocol of `bridge/src/line_child.rs`, blocks the emulation at every output |
| `MspiceEndpoint.cs` (power, emu#028) | WFI, SCR.SLEEPDEEP, PWR and RCC writes as `power` lines; limits in `docs/power.md` |
| `mspice.resc` | Start script used by `bridge/src/renode.rs` |

Renode compiles the `.cs` files at start (`include @file.cs`). Started by
mspice-emu as:

```sh
downloads/renode/renode --disable-gui --console --plain -e \
  'path add @<repo>/renode; $platform=@<repo>/renode/stm32f4.repl; $firmware=@<elf>; $port=<port>; $chip="stm32f4"; i @<repo>/renode/mspice.resc'
```
