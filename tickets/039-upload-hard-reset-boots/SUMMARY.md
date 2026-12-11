# 039 - Summary

- Result: done. After `mspice-emu upload` and the hard reset the new
  firmware boots in the same run, also when the old firmware ran from the
  flash before. A guest reset during the run still gives `EMU010`.
- Cause: not `-no-reboot`. The ESP32-S3 cache model of the Espressif QEMU
  fork copies a flash page into its RAM mirror by the RAM pointer when the
  MMU maps it. QEMU did not notice the write and kept the code it had
  translated from the old firmware's content of the same flash pages. The
  new app ran old code (InstrFetch in `esp_rtc_init`, the panic handler in
  flash too), looped through panic resets, and `-no-reboot` ended QEMU:
  `EMU010`. The upload test of emu#023 started the upload at 1 ms, before
  blink's app ran from flash, so it never saw it.
- Fix: new patch `qemu/patches/0009-esp32s3-cache-flash-refresh.patch`
  (page into the mirror by `address_space_write`, which drops translated
  code of that RAM).
- Merged into: `dev` (by the main session)
- Version impact: Z
- Last complete progress: commit 0b23481 (`PROGRESS.md`)

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-11 | Keep `-no-reboot`; fix the cache model instead | R2 keeps `EMU010` for panic and watchdog; the reset after the upload is an EN reset (direct machine reset in patch 0005), not a guest reset request |
| 2026-12-11 | New patch file `0009` instead of a change to `0005` | another agent adds `0007`/`0008` (emu#038, emu#040) in parallel; `0009` touches only `hw/misc/esp32s3_cache.c`, so the order does not matter |
| 2026-12-11 | No reset of whole MMU entries (only the invalid bit is set at reset, as upstream) | tried with it; the test passes without it, so not needed for this ticket |
| 2026-12-11 | C4 (wrong MD5) covered by the unit test `md5_mismatch_is_emu053` (`bridge/src/upload/tests.rs`) | the ROM computes the MD5 of what it wrote, so a corrupt image cannot give a mismatch through QEMU; the upload code path is unchanged |
| 2026-12-11 | Example README shows the ROM banner and `<>` of `uart_echo` from the test engine run | `auto_reset.cir` needs MSpice#057 (not released); the test engine `Board` models the same circuit |

## Tests

New in `cli/tests/esp32/upload.rs` (`speed_medium_upload`):
`upload_after_the_firmware_ran_boots_the_new_image` (C1: blink runs 60 ms,
upload of `uart_echo`, banner and `<>`, then `abc` echoed; failed before
the patch with `EMU010` and a panic loop on UART0) and
`panic_of_the_uploaded_firmware_is_emu010` (C3: uploaded `panic` firmware
ends the run with `EMU010`). Existing `guest_crash_is_emu010_without_leftover_process`
(C3 without upload) and the emu#023 upload tests pass unchanged.

| Command | Result (summary line) |
|---|---|
| `cargo test --workspace --release --locked -- --skip speed_medium` | all ok, 247 passed, 0 failed |
| `cargo test --release --locked -p mspice-emu --test esp32 -- speed_medium` (QEMU rebuilt with 0009) | ok, 38 passed, 0 failed |
| avr, stm32, rtl `speed_medium` | not run locally (no simavr, Renode, Verilator build); CI runs them, no code there changed |
| `cargo fmt --all --check` | ok |
| clippy 1.100 Docker (`-D warnings`) | CLIPPY 0 |

## Test changes

None. New helpers `serve_with` and `short_image_of` in the test file;
existing tests call them with the old arguments.

## Open points

- The cache model also clears a page of the mirror (0xdeadbeef) when one
  MMU entry is unmapped, even if another entry maps the same page; not seen
  in a test, left as upstream.
