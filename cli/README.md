# cli

Command line tool `mspice-emu`. Licence: GPL-2.0-or-later.

```sh
cargo run --release --locked -p mspice-emu -- list-targets
cargo run --release --locked -p mspice-emu -- demo
cargo run --release --locked -p mspice-emu -- serve --target scripted --encoding json
```

## serve

`mspice-emu serve --target <id> [--firmware <file>] [--listen <address>] [--encoding cbor|json]`
serves one engine over the draft protocol (MSpice `docs/protocol/DRAFT.md`,
version 0), then exits.

- `--firmware`: Intel HEX or ELF; needed by `atmega328p`. Run from the
  repository root (the bridge program is `downloads/simavr/mspice-emu-simavr`).

- Address: `tcp:127.0.0.1:<port>`, `tcp:[::1]:<port>` (loopback only),
  `unix:<path>` (not Windows), `pipe:<name>` (Windows, `\\.\pipe\<name>`).
  Default `tcp:127.0.0.1:0` (free port). Encoding default: `cbor`.
- Stdout: one line `listening on <address>` with the bound address.
- Exit 0 after `bye` `done`. Exit 1 with `error <Pxxxx>: <text>` on a
  protocol error (sent or received), `EMU027` if the client closes without
  `bye`.

## Version as JSON (contract for mspice-studio)

`mspice-emu --version --json` prints exactly one line to stdout, exit 0:

```json
{"name":"mspice-emu","version":"0.0.0","protocol":{"min":0,"max":0}}
```

- Key order is fixed: `name`, `version`, `protocol` (`min`, `max`).
- `version`: crate version. `protocol`: supported co-simulation protocol
  versions (integers), from `bridge/src/version.rs`.
- Adding a key: Z. Removing or renaming a key: Y before 1.0, X after.

## Targets

`scripted` (built in), `atmega328p` (simavr, after `sh scripts/fetch-avr.sh`),
`esp32` and `esp32s3` (QEMU, after `sh scripts/fetch-esp32.sh`), `stm32f4` and `stm32g0`
(Renode, after `sh scripts/fetch-stm32.sh`) can be started. `list-targets`
status: `available`, `not built` (fetch script not run) or `planned`.
`rtl_verilator` (emu#008) is planned.

### atmega328p (emu#005)

```sh
sh scripts/fetch-avr.sh            # simavr 1.7, avr-gcc 15.2.0; builds the bridge program
sh scripts/build-examples-avr.sh   # blink, pwm, adc, uart_echo into downloads/examples/avr/
cargo run --release --locked -p mspice-emu -- serve --target atmega328p \
    --firmware downloads/examples/avr/blink.hex --encoding json
```

- 16 MHz, `resolution_ps` 62500 (1 CPU cycle). Pins `PB0`-`PB5`, `PC0`-`PC5`,
  `PD0`-`PD7`; modes `out` and `in` on every pin, `adc` on `PC0`-`PC5`.
- Capabilities `sample` (ADC, AVcc = 5.0 V, result `floor(V * 1024 / 5)`,
  saturated to 0 and 1023) and `uart` (USART0: TX `PD1`, RX `PD0`; `baud` is
  the real rate `1e12 / bit time`, rounded, e.g. 9615 for `UBRR0` = 103).
- No `pwm` message: timer PWM is reported as `edge` events.
- UART frame time: simavr 1.7 counts a parity bit in every frame; the bridge
  program sets the real frame length (start, data, parity, stop bits of
  `UCSR0C`) before each RX and TX byte (emu#042). RXC is set 1 frame after
  the start bit. simavr's RX FIFO holds 63 bytes; a byte that does not fit
  is lost with `EMU033` (the firmware sees `DOR0`).
- Linux or WSL only (simavr build).

### esp32s3 (emu#006)

```sh
sh scripts/fetch-esp32.sh            # QEMU esp-develop-9.2.2-20261109 source, ESP-IDF v6.1.1,
                                     # xtensa-esp-elf; builds QEMU with qemu/patches (about 3 min)
sh scripts/build-examples-esp32.sh   # blink, ledc, uart_echo, idle, panic, gpio_bank1, uart_route into downloads/examples/esp32s3/
cargo run --release --locked -p mspice-emu -- serve --target esp32s3 \
    --firmware downloads/examples/esp32s3/blink.bin --encoding json
```

- Firmware: a merged flash image of 2, 4, 8 or 16 MiB (bootloader at 0,
  e.g. `esptool merge-bin --pad-to-size 4MB`). Checked before QEMU starts.
- Time: `-icount shift=2`, 4 ns per instruction of either core (both cores
  share one virtual clock). `resolution_ps` 1. The cores take turns of 1000
  instructions (patch 0004), so events do not depend on the `advance` step
  size. ROM, bootloader and ESP-IDF start take about 41 ms of virtual time;
  the ROM prints its banner on UART0 in that time.
- Pins `GPIO0`-`GPIO21`, `GPIO26`-`GPIO48`; modes `out` and `in`. Plain
  outputs on all of them, `GPIO32`-`GPIO48` through `GPIO_OUT1` and
  `GPIO_ENABLE1` (emu#038); a write to the missing `GPIO22`-`GPIO25` is
  never reported.
- Capabilities `pwm` (LEDC, 8 channels: `ledc0`-`ledc7`; without agreed
  `pwm` the endpoint sends the PWM as `edge` events) and `uart` (default
  pins UART0: TX `GPIO43`, RX `GPIO44`; UART1: TX `GPIO17`, RX `GPIO18`;
  `baud` is `1e12 / bit time` rounded, bit time from the clock divider:
  115201 for 115200 at APB 80 MHz).
- UART pins follow the GPIO matrix (emu#040): a `uart` output carries every
  pin whose `GPIO_FUNCn_OUT_SEL_CFG` routes the UART's TXD (output enabled),
  else the default TX pin; a `uart` input on a pin (mapped `in`) reaches the
  UART whose RXD `GPIO_FUNCn_IN_SEL_CFG` takes from that pin at the byte's
  time, else the UART with that default RX pin. A rerouting applies from the
  next byte. A byte on a pin no UART listens on is dropped: `EMU013` once
  per pin. UART2 is not routed.
- Not modelled: RMT, MCPWM, PCNT, ADC, Wi-Fi, Bluetooth (EMU-01 to EMU-04).
  A write to RMT gives `EMU017` once per register.
- A guest reset (panic, watchdog, `esp_restart`) ends QEMU (`-no-reboot`):
  `EMU010` with "during the run".
- Linux only (QEMU build). Needs a C compiler, ninja, pkg-config, glib,
  libgcrypt, libslirp, pixman, python3 with venv, cmake.

#### EN, strapping, upload (emu#023)

- Pin `EN` (mode `in` only): low stops the chip (outputs reported low,
  SRAM cleared); the rising edge latches `GPIO0`, `GPIO45`, `GPIO46` and
  restarts the ROM. `GPIO0` low: ROM download mode (`boot:0x0
  (DOWNLOAD(USB/UART0))`); high: flash boot. `GPIO0` low with `GPIO46`
  high: `EMU050`. Mode `in` also on `GPIO3`, `GPIO45`, `GPIO46`. Inputs at
  time 0 set the power-on strapping; `EN` low at time 0 holds the chip.
  Defaults: internal pulls (`GPIO0` high, others low), `EN` high.
- Flash writes of the guest (upload, NVS) stay in the run; the
  `--firmware` file never changes.
- Efuses `DIS_USB_SERIAL_JTAG_DOWNLOAD_MODE` and `DIS_USB_OTG_DOWNLOAD_MODE`
  are set: the ROM downloads over UART0 only (USB is not modelled).
- `--serial tcp:127.0.0.1:<port>` adds the board's USB-UART bridge: pins
  `DTR`, `RTS` (mode `out`, idle high, low = asserted) for the auto-reset
  circuit in the netlist, TXD/RXD wired to UART0. Stdout first line
  `serial port on <address>`.
- `mspice-emu upload <image> --port <address> [--baud <n>]` hands a flash
  image (offset 0) to that port. The endpoint runs esptool's ROM path in
  simulated time: classic reset (RTS low; after 100 ms DTR low, RTS high;
  after 50 ms DTR high), `SYNC` (1000 ms), `CHANGE_BAUDRATE` (not at
  115200), `SPI_ATTACH`, `SPI_SET_PARAMS`, `FLASH_DEFL_*`, `SPI_FLASH_MD5`,
  hard reset (RTS low for 100 ms). Stdout: `connected to <address>, <n>
  bytes`, one line `<t> ms <step>` per step, last `<t> ms done`; exit 0.
  The new firmware boots in the same run, also when the old one ran from
  the flash cache before (emu#039, patch `0009`). Example:
  `examples/esp32s3-upload/`.
- One upload per connection; the request is taken at the next `advance`
  (start time = its start). `esptool.py --port socket://` is not supported
  (it needs wall-clock timing).

### esp32 (emu#021)

Same QEMU and scripts as `esp32s3`; `scripts/fetch-esp32.sh` also runs
`scripts/fetch-esp32-rom.sh` (ESP32 ROM images, pinned SHA-256, into
`downloads/esp32/rom/`; never committed or shipped).

```sh
sh scripts/build-examples-esp32.sh   # also blink, ledc, uart_echo, idle, missing_pins into downloads/examples/esp32/
cargo run --release --locked -p mspice-emu -- serve --target esp32 \
    --firmware downloads/examples/esp32/blink.bin --encoding json
```

- Firmware: flash image as for `esp32s3`, chip ID 0 (ESP32) in the image
  header; an ESP32-S3 image is `EMU018`.
- Time as for `esp32s3` (`-icount shift=2`, fixed core turns).
- Pins `GPIO0`-`GPIO23`, `GPIO25`-`GPIO27`, `GPIO32`-`GPIO39` (ESP-IDF's
  valid GPIOs); modes `out` on all but `GPIO34`-`GPIO39` (input-only: `out`
  there is `P0010` `invalid value for 'pin' in 'pinmap': GPIO34 is
  input-only on esp32`), `in` on the UART RX pins. A write to the missing
  `GPIO24`, `GPIO28`-`GPIO31` is never reported (emu#044).
- Capabilities `pwm` (LEDC: high speed `ledc_hs0`-`ledc_hs7`, low speed
  `ledc_ls0`-`ledc_ls7`) and `uart` (UART0: TX `GPIO1`, RX `GPIO3`; UART1:
  TX `GPIO10`, RX `GPIO9`; UART2: TX `GPIO17`, RX `GPIO16`; bit time from
  `UART_CLKDIV` and the APB clock (40 MHz in the ROM, 80 MHz after the
  PLL) or REF_TICK). No receiver clock gate: no byte is dropped.
- Not modelled: as `esp32s3`; a write to RMT or PCNT gives `EMU017` once
  per register (blocks that ESP-IDF sets up at every start, such as I2S
  or RTC IO, are silent). No TX FIFO back pressure (as `esp32s3`): the
  firmware writes bytes faster than the line, the bridge queues up to
  1024 per UART (`EMU015` beyond).
- Flash image: the bootloader header is at 0x1000 (ESP-IDF's ESP32
  layout).
- No `EN`, strapping inputs or `--serial` (emu#023 is `esp32s3` only):
  `--serial` with `--target esp32` is `EMU055`.

### Modules and memory (emu#022)

`--module <name>` with `esp32`, `esp32s3`: flash and PSRAM size of a module
variant (`mspice-emu modules`); `mspice-emu mem <elf> --module <name>`:
static use per region; runtime heap and stack report at the end of `serve`.
See [docs/memory.md](../docs/memory.md).

### stm32f4, stm32g0 (emu#007)

```sh
sh scripts/fetch-stm32.sh            # Renode 1.17.1 portable, Arm GNU Toolchain 15.2.Rel1
sh scripts/build-examples-stm32.sh   # blink, pwm, adc, uart_echo into downloads/examples/stm32/{f4,g0}/
cargo run --release --locked -p mspice-emu -- serve --target stm32f4 \
    --firmware downloads/examples/stm32/f4/blink.elf --encoding json
```

- Chips: STM32F407 (`stm32f4`, Cortex-M4) and STM32G071 (`stm32g0`,
  Cortex-M0+) on Renode's shipped platforms plus the own platform files,
  models and endpoint in `renode/`. Renode runs headless as a child process;
  the endpoint connects back to `mspice-emu` over TCP on 127.0.0.1.
- Firmware: ELF for the chip's core (`Tag_CPU_arch` v7-M/v7E-M for F4,
  v6-M/v6S-M for G0). Checked before Renode starts.
- Time: 16 MHz HSI, one instruction per cycle; `resolution_ps` 1. Timers,
  ADC and USART are own models (`renode/Stm32Timer.cs`, `Stm32Adc.cs`,
  `Stm32Usart.cs`): Renode's timer counts ARR instead of ARR + 1 ticks per
  period, its UARTs send without line time.
- Pins `PA0`-`PD15`; modes `out` and `in`, `adc` on the ADC pins (F4:
  `PA0`-`PA7`, `PB0`, `PB1`, `PC0`-`PC5`; G0: `PA0`-`PA7`, `PB0`-`PB2`,
  `PB10`). Timer outputs: TIM2 to TIM5 (F4), TIM2 and TIM3 (G0) on their
  alternate function pins.
- Capabilities `sample` (ADC, 12 bit, 3.3 V: `floor(V * 4096 / 3.3)`,
  saturated to 0 and 4095) and `uart` (USART1: TX `PA9`, RX `PA10`; USART2:
  TX `PA2`, RX `PA3`; `baud` is `1e12 / bit time` rounded: 9598 for `BRR`
  1667). A byte reaches the receiver only if it is on at the start bit and
  at the stop bit.
- No `pwm` message: timer PWM is reported as `edge` events.
- Not modelled: PLL and other clocks, DMA, I2C, SPI, CAN, USB, input
  capture, timer slave modes. A write to an unmodelled register gives
  `EMU017` once per register (`<peripheral>+<offset>`).
- Linux. `scripts/fetch-stm32.ps1` fetches the Windows builds (not run on
  Windows yet).

### rtl_verilator (emu#008)

```sh
sh scripts/fetch-verilator.sh        # Verilator 5.054 from source into downloads/verilator/install/
cargo run --release --locked -p mspice-emu -- serve --target rtl_verilator \
    --design examples/rtl/blink.v --pins examples/rtl/blink.pins \
    --clock-hz 50000000 --encoding json
```

- Portable Verilog RTL, top module in `--design` (files it includes: same
  folder). No vendor tools, primitives (`BUFG`) or IP: Verilator fails with
  `EMU025`.
- Pins file: one pin per line, `in <port>`, `out <port>`, `clock <port>`
  (exactly one), `#` comments. Only 1-bit `input`/`output` ports.
- Build: `verilator --cc --exe --build` with `fpga/driver.cpp` into
  `downloads/rtl-cache/<key>/` (key: design, pins file, driver, Verilator
  build); the next start of the same design skips the build. Files the
  design includes are not part of the key: delete the cache after changing
  them.
- Time: the clock port is 1 at 0 ps and toggles every half period
  `1e12 / (2 * clock-hz)` ps (whole ps only); `resolution_ps` 1. Zero-delay,
  2-state RTL: an output edge carries the time of the clock edge that caused
  it, several outputs at one edge come in pins-file order. An `in` edge
  takes effect at the next clock edge at or after its time.
- `$display` output goes to the `serve` stderr; `$finish` stops the run with
  `EMU026`.
- Linux only. Windows and macOS: `planned` (`EMU002`); macOS is not tested
  in CI with Verilator, Windows follows with emu#019.

| Code | Meaning | Exit code |
|---|---|---|
| `EMU001` | Unknown target | 1 |
| `EMU002` | Target is planned and cannot be started yet | 1 |
| `EMU003` | Unknown pin | 1 |
| `EMU004` | Time goes backwards | 1 |
| `EMU005` | Invalid script | 1 |
| `EMU006` | Wrong arguments | 2 |
| `EMU007` | Output cannot be written | 1 |
| `EMU008` | Target needs a downloaded file that is missing | 1 |
| `EMU009` | Emulator program cannot be started | 1 |
| `EMU010` | Emulator program exited before the handshake or during the run | 1 |
| `EMU011` | Firmware missing, not a valid AVR image, or for another chip | 1 |
| `EMU012` | ADC channel without mapped node, every target (run stops, connection closed without `bye`) | 1 |
| `EMU013` | Warning: UART byte dropped, receiver disabled; or bytes on a pin no UART listens on (esp32s3, once per pin) | - |
| `EMU014` | Warning: firmware changed an unmapped pin (once per pin) | - |
| `EMU015` | Emulator program reported an internal error | 1 |
| `EMU016` | Device model of another hook ABI version (QEMU patches) | 1 |
| `EMU017` | Warning: firmware wrote an unmodelled register (once per address) | - |
| `EMU018` | Firmware missing or not a valid ESP32-S3 flash image | 1 |
| `EMU019` | Firmware missing, not an ARM ELF, or for another STM32 core | 1 |
| `EMU020` | Fetched Renode is not the pinned release | 1 |
| `EMU022` | Warning: STM32 UART byte dropped, receiver disabled | - |
| `EMU023` | RTL pins file names a port the design does not have | 1 |
| `EMU024` | RTL pins file names a port wider than 1 bit or an `inout` port | 1 |
| `EMU025` | RTL design build failed (first Verilator error line) | 1 |
| `EMU026` | RTL design called `$finish` (run stops, connection closed without `bye`) | 1 |
| `EMU027` | Client closed the connection without `bye` | 1 |
| `EMU029` | An adapter offers a capability the endpoint does not implement (`checkpoint`; library error of `Endpoint::new`, no target offers it) | 1 |
| `EMU033` | Warning: AVR UART byte lost, receiver overrun (RX FIFO full) | - |
| `EMU050` | Invalid strapping at the rising edge of `EN` (esp32s3) | 1 |
| `EMU051` | `upload`: no sync from ROM bootloader within 1000 ms (stdout names the failed step) | 1 |
| `EMU052` | `upload`: image larger than the flash | 1 |
| `EMU053` | `upload`: ROM command failed or timed out, MD5 differs, or the simulation ended | 1 |
| `EMU054` | `upload`: image file cannot be read | 1 |
| `EMU055` | `upload`: serial port cannot be reached or the request is invalid | 1 |
| `P0001` to `P0013` | Protocol error (texts: MSpice `docs/protocol/DRAFT.md`) | 1 |

`EMU006` also covers listen addresses: `listen address '<addr>' is not a
loopback address`, `cannot listen on '<address>': <os error>` (exit 2).
`EMU006` also covers `target '<id>' needs '--firmware <file>'` (exit 2), and
for `rtl_verilator` `needs '--design <file>'` (or `--pins`, `--clock-hz`),
`<file>:<line>: <reason>` for the pins file and `clock-hz <n> gives a half
period that is not a whole number of ps` (exit 2).
