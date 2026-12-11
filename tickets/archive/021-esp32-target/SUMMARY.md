# 021 - Summary

- Result: done. Target `esp32` (ESP32, classic) in the Espressif QEMU fork
  next to `esp32s3`: bridge (`bridge/src/qemu.rs` struct `Chip`,
  `bridge/src/target.rs`), input-only GPIO34 to GPIO39 refused in `pinmap`
  (`P0010`), QEMU hooks `qemu/hooks/mspice_esp32_ledc.c` and
  `mspice_esp32_uart.c`, patch `qemu/patches/0006-esp32-classic-hooks.patch`,
  ROM download `scripts/fetch-esp32-rom.sh` (pinned SHA-256), examples
  `examples/esp32/{blink,ledc,uart_echo,idle}`, tests
  `cli/tests/esp32/classic.rs` and `bridge/tests/input_only.rs`.
- Merged into: `dev`
- Version impact: Y
- Last complete progress: commit `f4d0fc9`,
  `tickets/021-esp32-target/PROGRESS.md`

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-11 | ESP32 ROM (`esp32-v3-rom.bin`, `esp32-v3-rom-app.bin`) by `scripts/fetch-esp32-rom.sh` (pinned URL of the QEMU tag and SHA-256) into `downloads/esp32/rom/`, first `-L` dir; never committed or shipped | R4, C6, C7; independent of `ninja install` blobs (emu#018 disables them); whoever merges emu#018 second moves it into `rom.rs` |
| 2026-12-11 | Pins = ESP-IDF `SOC_GPIO_VALID_GPIO_MASK` (35 pins, no GPIO24, GPIO28 to GPIO31) instead of literal "GPIO0..39" (small deviation from R1) | same rule as the ESP32-S3 list: no pads that do not exist |
| 2026-12-11 | GPIO34 to GPIO39 offer no mode; `out` gives the ticket text (field `pin`) through the new adapter hook `output_refused`, `in` the general "not offered" text | no GPIO input model, as on esp32s3; ticket edge case text exactly |
| 2026-12-11 | Own LEDC model (high and low speed groups) and UART subclass for the ESP32 | esp32s3 and the shared QEMU models unchanged |
| 2026-12-11 | C5 as engine-side decode of the TX line at a wrong baud (bytes differ), positive at the reported baud | the QEMU UART takes RX bytes, not bits; a wrong engine baud cannot corrupt bytes inside the model |
| 2026-12-11 | Patch 0006 resets a core reset by the other core alone and at once (no machine reset from the main loop) | that reset ran at a host-time dependent point: events depended on the step size and differed between runs |
| 2026-12-11 | eFuse operations 100 us instead of 100 ms (as the ESP32-S3 model) | the ROM polls; 100 ms of I/O polling took minutes under `-icount` |
| 2026-12-11 | Blocks that ESP-IDF sets up at every start (analog, RTC IO, SENS, SDIO, APB control, I2S) silent; RMT and PCNT keep `EMU017` | as under the ESP32-S3 catch-all region; otherwise every run gives 25 warnings |
| 2026-12-11 | No TX FIFO back pressure; bridge core TX queue 1024 bytes (was 256) | back pressure tried: polling under `-icount` made each start about 10 s slower; ESP32 ROM banner is 325 bytes; esp32s3 only sees a higher `EMU015` limit |
| 2026-12-11 | Flash image check reads the bootloader header at 0x1000 on the ESP32 (0 on the ESP32-S3) | ESP-IDF flash layout of the ESP32 |
| 2026-12-11 | Extra examples `ledc` and `idle`; `blink` also drives GPIO33 | R2 tests (LEDC as `pwm`, `EMU017`) and the GPIO_OUT1 path |
| 2026-12-11 | Not modelled: ESP32 UART two-stop-bit workaround, LEDC fade and hpoint | not needed by R1 to R4 |
| 2026-12-11 | Merge with emu#023 (ESP32-S3 upload): ESP32 patch renumbered to `0006` (applies after 023's `0005`; GPIO_OUT1/ENABLE1 cleared in 023's GPIO reset); `Chip` got a `strapping` list, `EN` only on esp32s3; `--serial` with `--target esp32` is `EMU055`; `snapshot=on` for both chips | emu#023 models EN, strapping and the USB-UART bridge for the ESP32-S3 only; the ESP32 strapping pins differ (GPIO0, 2, 5, 12, 15) and are not requested by emu#021 |
| 2026-12-11 | Windows: QEMU targets are Linux only (as esp32s3); the fast tests (target list, pinmap, flash image, `EMU008`) run on Windows in CI | no Windows QEMU build in this project |
| 2026-12-11 | CI cache for the ESP32 example images proposed in `tickets/archive/021-esp32-target/ci-emulators-cache.yml` (workflow is protected) | without it the four classic examples are rebuilt in each emulators run; tests pass either way |

## Rejected approaches

- TX FIFO back pressure in the UART subclass (`TXFIFO_CNT` from the line
  time): correct, but about 10 s slower per start under `-icount`.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --workspace --release --locked -- --skip speed_medium --skip speed_slow` | all pass |
| `cargo test --release -p mspice-emu --test esp32` (incl. speed_medium) | 35 passed, 76 s (16 esp32, all esp32s3 unchanged) |
| Docker clippy 1.100 `-D warnings`, `cargo fmt --check` | clean |

## Test changes

- TC-021-1: target list rows in `cli/tests/cli.rs` and
  `bridge/tests/target.rs` (row `esp32` added).
- TC-021-2: help line in `cli/tests/cli.rs` names the `esp32` flash image.

## Open points

- Overlap with emu#018 (not on dev yet): `qemu.rs`/`target.rs`
  restructured, `THIRD_PARTY.md` rows; ESP32 ROM into `rom.rs` at that
  merge.
