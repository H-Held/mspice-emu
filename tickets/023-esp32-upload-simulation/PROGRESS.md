# 023 - Progress

Updated: 2026-12-11 14:40 UTC

## State

Step 1 of 5 done: EN and strapping on `esp32s3` (R1).

- Line protocol: `input <ps> <gpio|EN> <0|1>` (pending like `uart`,
  dropped by `discard`). ABI header: `mspice_emu_input_handler`,
  `mspice_emu_fail`, pseudo pins `MSPICE_EMU_PIN_EN`, `MSPICE_EMU_PIN_START`
  (ABI stays 1: additions only).
- Patch `0005`: EN low stops both cores, clears internal SRAM, reports
  driven pins low. EN high latches GPIO0 (bit 3), GPIO46 (bit 2), GPIO45
  (bit 5) into `GPIO_STRAP`, then `qemu_system_reset` at once (vCPU thread,
  `-icount`). GPIO0 low + GPIO46 high: `EMU050`. Start at time 0 after the
  inputs of time 0 (cores held until then). GPIO outputs, IO_MUX, system
  timer counters reset with the machine.
- Rust: pin `EN` (input only), inputs on GPIO0, GPIO3, GPIO45, GPIO46;
  `Error::Strapping` (`EMU050`); flash drive `snapshot=on`.

## Next step

2. Uploader core `bridge/src/upload/`: ESP ROM serial protocol (SLIP,
   SYNC, CHANGE_BAUDRATE, SPI_ATTACH, SPI_SET_PARAMS, FLASH_DEFL_*,
   SPI_FLASH_MD5), classic DTR/RTS reset, hard reset, virtual time,
   `EMU051`, `EMU052`, `EMU053`. Unit tests with a fake ROM.
3. Virtual USB-UART on `serve --target esp32s3 --serial <address>`: pins
   `DTR`, `RTS` (out), bytes to UART0 inside the endpoint; port protocol;
   `mspice-emu upload <bin> --port <address> [--baud <n>]` as client.
4. Raw byte mode on the same port for `esptool.py --port socket://...`
   (virtual time paced to wall time).
5. `examples/esp32s3-upload/` (netlists with and without EN capacitor,
   cosim config), test engine with the circuit model, docs, CHANGELOG.

## Decisions and assumptions

- 2026-12-11: One endpoint, not two. The USB-UART bridge of the board is
  part of the `esp32s3` endpoint (`--serial <address>`): DTR/RTS are its
  output pins, so the engine's auto-reset circuit decides EN/GPIO0 (R3).
  Bytes between bridge and UART0 stay inside the endpoint. Reason: two
  endpoints that both send events need endpoint checkpoints (emu#016) or
  lookahead in the engine (MSpice#057 not done); inside one process the
  uploader and QEMU run in lockstep, deterministic. `upload --port` and
  `esptool.py --port socket://` both connect to that port (R2).
- 2026-12-11: Strap bits from ESP-IDF v6.1.1 `soc/esp32s3/.../boot_mode.h`
  (bit 3 GPIO0, bit 2 GPIO46) and `rtc_init.c` (bit 5 GPIO45). GPIO3 (JTAG
  source) is sampled for the EMU050 text only. Defaults = internal pulls
  (GPIO0 up, GPIO45/46 down, GPIO3 0). Power-on mode is now `0x8`
  (SPI_FAST_FLASH_BOOT) instead of QEMU's default `0x4`; all emu#006 tests
  pass unchanged.
- 2026-12-11: EN not mapped: chip starts at time 0 as before. EN level
  before its first input: high.
- 2026-12-11: EN low = chip powered down: SRAM cleared (else the APP CPU's
  ROM finds the old boot address and runs the old firmware), outputs
  reported low (no high-Z in the protocol).
- 2026-12-11: Reset synchronous in the virtual timer (vCPU thread). A
  reset request waits for the main loop; meanwhile idle cores let the
  clock warp to the next deadline, so the restart time would depend on the
  `advance` step. Test `en_pulse_does_not_depend_on_the_step_size`.
- 2026-12-11: `snapshot=on` on the flash drive: ROM writes (upload) and NVS
  writes never change the `--firmware` file (data loss otherwise).
- 2026-12-11: No raw esptool mode on the serial port. esptool times its
  reads in wall-clock seconds; virtual time would have to be paced to the
  wall clock, then runs are not repeatable. R2 allows esptool *or* the
  built-in `upload`; only `upload` is offered.
- 2026-12-11: Upload host runs inside the endpoint (state machine in ps);
  `upload` only hands in the image and prints steps. Start time = start of
  the `advance` that takes the request.
- 2026-12-11: Host timing = esptool 5.x: control line write 1 ms apart,
  classic reset 100 ms / 50 ms, SYNC every 100 ms for 1000 ms, reply
  turnaround 1 ms, timeouts 3 s, erase 40 s/MB, MD5 8 s/MB, block 0x400.
- 2026-12-11: Codes: EMU053 ROM error/timeout/MD5/end of run, EMU054
  image unreadable, EMU055 port errors (reserved range EMU050-059).
- 2026-12-11: miniz_oxide (MIT OR Zlib OR Apache-2.0, used under MIT) for
  zlib; own MD5 (RFC 1321 tests).
- 2026-12-11: Efuses DIS_USB_SERIAL_JTAG_DOWNLOAD_MODE (BLK0 bit 132) and
  DIS_USB_OTG_DOWNLOAD_MODE (bit 159) set by patch 0005. Without them the
  ROM in joint download mode handles UART0 RX with device number 4
  (USB-Serial-JTAG, `UartDev` byte at 0x3FCEF14C), reads 0x5FFD0000 and
  panics (LoadStoreError) at the first SYNC, also in plain QEMU without
  the patches (wall clock: sometimes not). USB download is out of scope.
- 2026-12-11: System timer counters reset in the EN rise path, not in the
  device reset (the ROM resets the peripheral and expects time to go on).
- 2026-12-11: Patch number `0005`. emu#021 (ESP32 classic) may add patches
  too; who merges second renumbers if both use `0005`.

## Ideas

- Uploader `checkpoint` once emu#016 is on `dev` (state is plain data).

## Rejected approaches

- `qemu_system_reset_request` at EN rise: restart time depends on the step
  size (warp, see above).
- Uploader as its own protocol endpoint (`upload` listens, engine
  connects): needs multi-endpoint lockstep the engine does not have.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p mspice-emu --test esp32 -- upload::` | 6 passed |
| `cargo test --release -p mspice-emu --test esp32 -- speed_medium` (emu#006 tests) | 14 passed (one timeout under load 77, passes alone) |
| `cargo test --release -p mspice-emu-bridge --test abi` | 5 passed |

## Test changes

- TC-023-1: `cli/tests/cli.rs` `help_shows_every_command`: help gains the
  `--serial` and `upload` lines (R2, R3). Row in `docs/TEST_CHANGES.md`.

## Open problems

- Overlap: emu#018 changes `Qemu::start` (ROM path) and `target.rs`;
  emu#021 adds the ESP32 classic in `qemu.rs`/patches. Expect merge
  conflicts in `bridge/src/qemu.rs`, `bridge/src/target.rs`,
  `cli/tests/esp32.rs` (one `mod upload;` line here).
