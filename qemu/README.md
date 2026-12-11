# qemu

Device hooks and patches for the Espressif QEMU fork (ESP32-S3), stage E2,
emu#006. QEMU itself is not in this repository and not a submodule:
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
- The hook ABI for device models: `bridge/include/mspice_emu.h`
  (`MSPICE_EMU_ABI` 1).

All files here: GPL-2.0-or-later, no code from `simavr/`.
