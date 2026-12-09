# 020 - ESP32-S3 demo firmware for the product example

- Status: ready
- Difficulty: easy (combines existing `blink` and `uart_echo` examples, one test)
- Task: none
- Requested by: Henry
- Locked by: none
- Base: dev
- Branch: ticket/020-esp32s3-demo
- Merge into: dev
- Needs: none (emu#006 done)
- Related: MSpice#058 (circuit for this firmware), emu#018 (package ships the ELF), studio#011
- Decision: none
- Version impact: Y

## Goal

The product acceptance runs one ESP32 example in Studio: blinking pin, UART
text, one input pin. One small firmware shows all three.

## Requirements

- R1: `examples/esp32s3/demo/`: GPIO2 toggles every 1 ms (esp_timer, as
  `blink`); UART0 115200 8N1 sends `tick <n>\r\n` every 10 ms; GPIO4 input:
  on each rising edge UART sends `btn\r\n`.
- R2: Build like the other ESP32-S3 examples (same `sdkconfig.defaults`,
  same ESP-IDF version).
- R3: CI job `emulators` builds it and keeps `esp32s3-demo.elf` as artifact;
  emu#018 package includes it under `examples/bin/`.
- R4: Test in `cli/tests/esp32.rs` (`speed_medium`): 20 ms run, 20 edges on
  GPIO2 (1 ms ±1 %), lines `tick 0` … `tick 1`, one `btn` after an input edge
  sent by the test at 5 ms.
- R5: `examples/README.md` row for `demo`.

## Edge cases and errors

- No input edge: no `btn` line (test checks this too).

## Affected areas

- `examples/esp32s3/demo/` (new), `examples/README.md`, `cli/tests/esp32.rs`, CI build script that builds examples (not the workflow file, if the script loops over example folders; otherwise needs Henry's decision for `.github/`).

## Out of scope

- New emulator features.

## Decisions and assumptions

- 2026-12-09: Pins GPIO2, GPIO4, UART0 as in existing examples (assumed).
