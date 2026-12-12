# qemu

Device hooks and patches for the Espressif QEMU fork (ESP32-S3, stage E2,
emu#006; ESP32, emu#021). QEMU itself is not in this repository and not a submodule:
`scripts/fetch-esp32.sh` downloads the pinned source release and
`scripts/build-qemu.sh` builds it with the files here into
`downloads/esp32/qemu/`.

- `hooks/`: new files copied into `hw/misc/` of the QEMU source.
  - `mspice_emu_core.c`/`.h`: bridge core, plain C, line protocol to
    `mspice-emu` (see the header). Also built by `bridge/tests/abi.rs` with a
    C test host.
  - `mspice_emu_qemu.c`: user-creatable object `mspice-emu` (`-object
    mspice-emu,id=mspice`): time, timer and stdio for the core; needs
    `-icount`.
  - `esp32s3_ledc.c`/`.h`: LEDC model (8 channels, 4 timers) that reports
    PWM through the GPIO matrix.
  - `mspice_esp32_ledc.c`/`.h`: ESP32 LEDC model (high and low speed, 8
    channels and 4 timers each), same way; replaces `misc.esp32.ledc` in
    the `esp32` machine (emu#021).
  - `mspice_esp32_uart.c`/`.h`: ESP32 UART subclass with the hooks (TX bit
    time from `UART_CLKDIV` and the APB or REF_TICK clock, RX) (emu#021).
  - `mspice_emu_cpu.c`/`.h`: power state of core 0 (emu#028): `idle` at a
    halting WAITI, `active` with the CPU clock at the wake-up or a clock
    change; reported only after `power 1` from `mspice-emu`
    (`docs/power.md`).
- `patches/` (applied in order with `patch -p1`):
  - `0001`: hooks in GPIO (edges, output matrix), UART (TX bit time, RX,
    receiver off), unimplemented devices (`EMU017`), machine (LEDC), build
    files, QAPI object type.
  - `0002`: system timer keeps the tick fraction (no drift).
  - `0003`: RMT unimplemented device above the catch-all I/O region.
  - `0004`: fixed turns of the two cores under `-icount` (events do not
    depend on the `advance` step size).
  - `0005`: chip enable `EN` and strapping pins from the engine (emu#023):
    EN low stops the cores, clears the internal SRAM, reports driven pins
    low; EN high latches GPIO0, GPIO45, GPIO46 into `GPIO_STRAP` and resets
    the chip at once (GPIO0 low: ROM download mode). GPIO outputs, IO_MUX
    and system timer counters restart from their power-on state. Efuses
    `DIS_USB_SERIAL_JTAG_DOWNLOAD_MODE`, `DIS_USB_OTG_DOWNLOAD_MODE` set:
    download over UART0 only.
  - `0006`: `esp32` machine (emu#021): ESP32 GPIO offsets, pins 32 to 39
    (`GPIO_OUT1`, `GPIO_ENABLE1`, `GPIO_IN1`), IO_MUX registers mapped by
    pin, the two hooks above, APB clock to the UART; startup-only blocks
    (analog, RTC IO, SENS, SDIO, APB control, I2S) without `EMU017` (RMT
    and PCNT keep it); a core reset by the other core is reset alone at
    once (no machine reset from the main loop, which made runs differ);
    eFuse operations take 100 us instead of 100 ms (the ROM polls them,
    minutes under `-icount`).
  - `0007`: ESP32-S3 GPIO32 to GPIO48 as plain outputs (emu#038): offsets
    of `GPIO_OUT1`, `GPIO_ENABLE1` (with W1TS/W1TC) and `GPIO_IN1` for the
    bank 1 code of `0006`; a pin mask keeps the missing GPIO22 to GPIO25
    unreported.
  - `0008`: UART pins of the ESP32-S3 GPIO matrix (emu#040): the GPIO model
    keeps `GPIO_FUNCn_IN_SEL_CFG` and reports the TX and RX pins of UART0
    and UART1 to the bridge (`mspice_emu_uart_route`) at reset and after
    each change; the core then names the pins in its `uart` lines and
    takes RX bytes by pin (`rx` line).
  - `0009`: ESP32-S3 flash cache (emu#039): a page mapped into the cache's
    flash mirror is written with `address_space_write`, so QEMU drops code
    it translated from the page's old content. Without it the firmware
    booted after an `upload` ran the old firmware's code in the same run
    (panic loop, `EMU010`).
  - `0010`: power states (emu#028): WAITI and the end of its halt call
    `mspice_emu_cpu.c`; the ESP32-S3 clock model takes the CPU clock from
    writes to `SYSTEM_SYSCLK_CONF` and `SYSTEM_CPU_PER_CONF` (reads keep
    the reset values).
  - `0011`: the pin mask of `0007` for the ESP32 (emu#044): the missing
    GPIO24, GPIO28 to GPIO31 are never reported.
- ESP32 ROM images: not in the QEMU build; `scripts/fetch-esp32-rom.sh`
  (pinned SHA-256) into `downloads/esp32/rom/`, never committed or shipped.
- The hook ABI for device models: `bridge/include/mspice_emu.h`
  (`MSPICE_EMU_ABI` 1).

All files here: GPL-2.0-or-later, no code from `simavr/`.
