# ESP32 and ESP32-S3 memory (emu#022)

Does the firmware fit the module before there is hardware: module variants,
emulated flash and PSRAM size, static use per memory region, heap and stack
high-water marks of the running firmware.

## Modules

`mspice-emu modules [--json]` lists the variants of
`bridge/data/esp32-modules.txt`: name, chip, internal SRAM, RTC FAST, RTC
SLOW (KiB), PSRAM (MiB, `quad` or `octal`), flash (MiB). Names are exact,
lower case, e.g. `esp32-s3-wroom-1-n8r2`. New module: one line there.

Unknown name: `error EMU041: unknown module '<name>'; see 'mspice-emu modules'`.

## serve --module

```sh
mspice-emu serve --target esp32s3 --firmware downloads/examples/esp32s3/mem.bin \
    --module esp32-s3-wroom-1-n8r2 --mem-report report.json
```

- Flash: QEMU gets a copy of the image padded with `0xFF` to the module's
  flash size; the flash chip then reports that size (JEDEC ID). The image
  file is never changed. Image larger than the module flash:
  `error EMU043: flash image '<path>' has <n> bytes, more than the <m> bytes flash of module '<name>'`.
- PSRAM: QEMU `-m <n>M` with the module's size; octal PSRAM with
  `-global ssi_psram.is_octal=true`. No PSRAM on the module: none in QEMU.
  Accesses past the end wrap as on the chip; no extra memory.
- Firmware built for quad PSRAM on an octal module (or the reverse) finds
  no PSRAM, as on the board.
- ESP32 with 8 MiB PSRAM (`esp32-wrover-e-*r8`): QEMU's ESP32 machine has
  at most 4 MiB. The ESP32 maps 4 MiB; the upper 4 MiB (himem bank
  switching) is not modelled, the firmware sees 4 MiB.
- Module for another chip or target:
  `error EMU042: module '<name>' is for <chip>, not for target '<target>'`.
- Without `--module`: as before (flash = image size, no PSRAM).

## Runtime report

With `--module` or `--mem-report <file>`, `serve` prints the report on
stdout after the session (exit code unchanged); `--mem-report` also writes
it as one JSON object.

```text
module esp32-s3-wroom-1-n8r2: esp32s3, SRAM 512 KiB, RTC FAST 8 KiB, RTC SLOW 8 KiB, PSRAM 2 MiB quad, flash 8 MiB
heap: internal min free at start <n> bytes, min free <n> bytes, drop <n> bytes
heap: spiram <total> bytes, min free at start <n> bytes, min free <n> bytes, drop <n> bytes
stack: main task min free <n> bytes
```

The values come from the firmware. It needs the ESP-IDF component
`examples/components/mspice_mem` and calls `mspice_mem_start()` first in
`app_main` (example: `examples/mem.c`, built as `examples/esp32*/mem`). The
component's idle hook prints a line on UART0 at most every 10 ms when a
value changed (format in `examples/components/mspice_mem/include/mspice_mem.h`).
Minimums are ESP-IDF's high-water marks (`heap_caps_get_minimum_free_size`,
`uxTaskGetStackHighWaterMark`): "at start" from the first line (at
`mspice_mem_start()`, includes the ESP-IDF start-up), "min free" from the
last line; "drop" is what the app took on top. The same lines appear on a real board's serial console.

- Firmware without the component: `heap: not reported (firmware lacks hooks)`,
  no error. JSON `{"module":...,"hooks":false}`.
- Firmware with PSRAM support but no PSRAM found:
  `heap: spiram none (firmware uses PSRAM, module '<name>' has none)` or
  `... none found)` (module with PSRAM of the other mode, or no module).
- Firmware without PSRAM support: `heap: spiram not used by the firmware`.

## mem

```sh
mspice-emu mem build/app.elf --module esp32-s3-wroom-1-n8 [--map <file>] [--partitions <file>] [--json]
```

Static use from the ESP-IDF build folder: `<name>.elf`, `<name>.map` and
`partition_table/partition-table.bin` next to it (other places with
`--map`, `--partitions`).

- Regions as `idf.py size` (esp-idf-size 2.4.0, same accounting, 0 bytes
  off; a test compares both): ESP32 `DRAM`, `IRAM`, `Flash Code`,
  `Flash Data`, `SPI DRAM`, `RTC FAST`, `RTC SLOW`; ESP32-S3 `IRAM`,
  `DIRAM`, `DRAM`, `Flash Code`, `Flash Data`, `External RAM`, `RTC FAST`,
  `RTC SLOW`. Only regions in use. Totals: the linker regions; flash and
  external RAM have none (address windows), use the app row.
- App row: the app partition (`factory`, else the first app partition)
  and the app image: `<name>.bin` next to the ELF, else the loaded ELF
  sections (`Total image size` of `idf.py size`).
- App larger than its partition:
  `error EMU040: app image <n> bytes does not fit partition '<p>' of <m> bytes`.
- Errors: not an Xtensa ELF
  `error EMU011: firmware '<path>' not found or not an Xtensa ELF`; ELF of
  the other chip `error EMU011: firmware '<path>' is not for <chip>`;
  map or partition table missing or invalid: `EMU044` with the file.
