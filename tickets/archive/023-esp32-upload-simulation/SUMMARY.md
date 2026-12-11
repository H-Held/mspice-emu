# 023 - Summary

- Result: done. ESP32-S3 upload simulation: `EN` and strapping pins (R1),
  ROM download mode over the simulated UART0, `serve --serial` (virtual
  USB-UART bridge, pins `DTR`/`RTS`), `mspice-emu upload` (R2, R3), new
  firmware boots from the written flash in the same run (R4), example
  `examples/esp32s3-upload/` with and without EN capacitor (R5). `EMU050`
  to `EMU055`.
- Merged into: `dev`
- Version impact: Y
- Last complete progress: `PROGRESS.md` on the ticket branch (`04a3064`),
  replaced by this summary.

## Result

- Line protocol `input <ps> <gpio|EN> <0|1>`; ABI header additions
  `mspice_emu_input_handler`, `mspice_emu_fail`, pseudo pins `EN`, `START`
  (ABI stays 1). ABI test host covers them.
- Patch `0005`: EN low stops both cores, clears SRAM, reports driven pins
  low; EN high latches GPIO0 (bit 3), GPIO46 (bit 2), GPIO45 (bit 5) into
  `GPIO_STRAP` and resets the chip synchronously; GPIO/IO_MUX reset;
  system timer counters reset at EN rise; efuses for UART-only download.
- Rust: `bridge/src/upload/` (ROM protocol host as state machine in ps,
  SLIP, MD5, port wrapper `UsbUart`), pin `EN`, `StartOptions::serial`,
  `serve --serial`, command `upload`.
- Upload of `uart_echo` (233472 bytes, 921600 baud) over the modelled
  circuit: done at 1903.587 ms simulated, 30 s wall.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-11 | One endpoint: USB-UART bridge inside the `esp32s3` endpoint (`--serial`), DTR/RTS as its output pins, bytes to UART0 internal | two event-sending endpoints need checkpoints or engine lookahead (MSpice#057 not done); in one process host and QEMU run in lockstep, deterministic |
| 2026-12-11 | No raw esptool mode on the port; only `mspice-emu upload` | esptool times reads in wall-clock seconds; pacing virtual time to the wall clock makes runs unrepeatable. R2 allows esptool or the built-in tool |
| 2026-12-11 | Upload host runs in the endpoint; `upload` hands in the image and prints steps; start = start of the `advance` that takes the request | deterministic timing in ps |
| 2026-12-11 | Host timing = esptool 5.x: control writes 1 ms apart, classic reset 100/50 ms, SYNC every 100 ms for 1000 ms, turnaround 1 ms, timeouts 3 s, erase 40 s/MB, MD5 8 s/MB, block 0x400 | same failure points as the real tool; the sequential DTR/RTS writes are what makes the missing EN capacitor fail (R5) |
| 2026-12-11 | Image always at offset 0 (merged image), no `--offset` | ticket names only `<bin>`; matches the `--firmware` format |
| 2026-12-11 | Strap bits from ESP-IDF v6.1.1 `boot_mode.h`, `rtc_init.c`; GPIO3 only in the EMU050 text; defaults = internal pulls; power-on mode now `0x8` instead of QEMU's `0x4` | real chip; all emu#006 tests pass unchanged |
| 2026-12-11 | EN unmapped: start at time 0 as before; EN level before first input high | compatibility |
| 2026-12-11 | EN low = power down: SRAM cleared, outputs reported low | else the APP CPU's ROM ran the old firmware; no high-Z in the protocol |
| 2026-12-11 | Reset synchronous in the virtual timer, not `qemu_system_reset_request` | request waits for the main loop; idle cores warp the clock meanwhile, restart time would depend on the step size |
| 2026-12-11 | Flash drive `snapshot=on` | ROM/NVS writes never change the `--firmware` file |
| 2026-12-11 | Efuses DIS_USB_SERIAL_JTAG_DOWNLOAD_MODE (BLK0 bit 132), DIS_USB_OTG_DOWNLOAD_MODE (bit 159) set | without them the ROM serves UART0 RX with device number 4 (`UartDev` byte 0x3FCEF14C), reads 0x5FFD0000, panics at the first SYNC; also in plain QEMU. USB download is out of scope |
| 2026-12-11 | System timer counters reset in the EN path, not in the device reset | the ROM resets the peripheral and expects time to go on |
| 2026-12-11 | Codes EMU053 (ROM error, timeout, MD5, end of run), EMU054 (image unreadable), EMU055 (port) | reserved range EMU050-059 |
| 2026-12-11 | miniz_oxide 0.9.1 (used under MIT) + adler2; own MD5 | zlib stream as esptool sends; MD5 small, RFC 1321 tests |
| 2026-12-11 | MSpice netlists not run in CI; test engine `Board` models the circuit (ideal switches, EN RC 13.863 ms) | MSpice#057 (`--cosim`) is blocked |
| 2026-12-11 | Patch number `0005` | next free; emu#021 may also add patches, second merger renumbers |

## Rejected approaches

- `qemu_system_reset_request` at EN rise: restart time depends on the step.
- Uploader as its own protocol endpoint: needs multi-endpoint lockstep.
- Counter reset in the system timer device reset: ROM panicked at SYNC
  (cause found later: efuses, see Decisions); kept in the EN path anyway.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --workspace --release --locked -- --skip speed_medium` | all ok, 0 failed |
| `cargo test --release -p mspice-emu --test esp32 -- upload::` | 14 passed |
| `cargo test --release -p mspice-emu --test esp32 -- speed_medium --skip upload::` | 14 passed |
| `cargo test --release -p mspice-emu-bridge --lib upload` | 15 passed |
| `cargo test --release -p mspice-emu-bridge --test abi` | 5 passed |
| `sh scripts/build-qemu.sh` (clean, patches 0001-0005) | built |
| clippy Rust 1.100 `-D warnings` | 0 |

## Test changes

- TC-023-1: `cli/tests/cli.rs` `help_shows_every_command` gains the
  `--serial` and `upload` lines (R2, R3). Row in `docs/TEST_CHANGES.md`.

## Not verified, open points

- Real MSpice run of `examples/esp32s3-upload/*.cir` (needs MSpice#057).
- Overlap: emu#018 changes `Qemu::start`/`target.rs`, emu#021 adds the
  ESP32 classic and patches; expect conflicts in `bridge/src/qemu.rs`,
  `bridge/src/target.rs`, `cli/tests/esp32.rs`, patch numbers.
