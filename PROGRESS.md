# 039 - Progress

- Reproduced: blink runs 60 ms, then upload of uart_echo; after the hard
  reset the app panics in a loop (InstrFetch in esp_rtc_init, panic handler
  in flash too); with -no-reboot EMU010. The existing upload test starts the
  upload at 1 ms (blink's app never ran), so it passed.
- Cause: the ESP32-S3 cache model writes mapped flash pages into its RAM
  mirror by the RAM pointer, so TCG keeps code translated from blink's
  content of the same pages. Fix in new patch
  qemu/patches/0007-esp32s3-cache-mmu-reset.patch (address_space_write).
- Open: check whether the MMU reset part is needed, tests, docs, example.
