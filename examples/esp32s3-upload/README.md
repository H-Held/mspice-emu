# esp32s3-upload (emu#023)

Firmware upload through the ROM bootloader of the simulated ESP32-S3,
driven by the board's auto-reset circuit in the circuit simulation.

| File | Content |
|---|---|
| `auto_reset.cir` | USB-UART DTR/RTS, two NPN (Q1 to EN, Q2 to GPIO0), EN pull-up 10 kOhm with 1 uF |
| `auto_reset_no_cap.cir` | same without the EN capacitor (R5 negative case) |
| `cosim.toml` | pin map for MSpice (`DTR`, `RTS` out; `EN`, `GPIO0` in) |

## Run

```sh
# 1. Endpoint: firmware in flash, USB-UART bridge on port 7601.
mspice-emu serve --target esp32s3 --firmware downloads/examples/esp32s3/blink.bin \
  --listen tcp:127.0.0.1:7600 --serial tcp:127.0.0.1:7601
# 2. Circuit (needs MSpice#057):
mspice run examples/esp32s3-upload/auto_reset.cir --cosim examples/esp32s3-upload/cosim.toml
# 3. Upload (flash offset 0: merged image, e.g. `idf.py merge-bin`):
mspice-emu upload app-merged.bin --port tcp:127.0.0.1:7601 --baud 921600
```

`upload` prints the steps with the simulated time and exits 0 after the
hard reset; the new firmware then boots from the written flash in the same
run. Steps: `reset into download mode`, `sync`, `change baud rate to <n>`
(not at 115200), `attach flash`, `erase and write <n> bytes (<m>
compressed)`, `verify`, `hard reset`, `done`.

Boot of the new firmware in the event list (`uart` events on `GPIO43`,
here `uart_echo` of `examples/esp32s3/`, logs off; about 14 ms after
`hard reset` EN crosses V_IH):

```
ESP-ROM:esp32s3-20210327
Build:Mar 27 2021
rst:0x1 (POWERON),boot:0x8 (SPI_FAST_FLASH_BOOT)
SPIWP:0xee
mode:DIO, clock div:1
load:0x3fce2820,len:0x5c8
load:0x403c8700,len:0xbe0
load:0x403cb700,len:0x2b4c
entry 0x403c88dc
<>
```

Its pin changes follow as `edge` events. A panic or watchdog reset of the
new firmware still ends the run with `EMU010` (`-no-reboot`).

With `auto_reset_no_cap.cir` the upload fails:

```
<t> ms failed step 'reset into download mode': ROM reports boot:0x8 (SPI_FAST_FLASH_BOOT), not download mode; GPIO0 must be low at the rising edge of EN
error EMU051: no sync from ROM bootloader within 1000 ms
```

Reason: the host sets DTR and RTS one after the other (esptool classic
reset). For one control transfer both are asserted: no transistor
conducts, EN rises at once while GPIO0 is still high. With the capacitor EN
crosses V_IH about 13.9 ms later, when GPIO0 is already low.

## Status

MSpice#057 (engine side of the co-simulation) is not released. Until
then the netlists are not run in CI. The same circuit is modelled by the
test engine `Board` in `cli/tests/esp32/upload.rs` (ideal switches, EN
rise delayed by the RC time), which checks both cases against QEMU, also
with the old firmware running 60 ms before the upload (emu#039).
