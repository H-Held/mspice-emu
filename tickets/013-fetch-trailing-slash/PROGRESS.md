# 013 - Progress

- 2026-12-11: new test `rejects_destination_with_trailing_slash`
  (`tools/hygiene/tests/fetch.rs`): failed before the fix with
  `FETCH002: download failed` (as the ticket says), passes after.
- 2026-12-11: `scripts/fetch.sh`: destination ending in `/` -> `FETCH003`.
- Local full run: 150 passed; 41 failed only in `esp32.rs`, `stm32.rs`,
  `rtl.rs` (QEMU, Renode, Verilator not built on this machine; CI job
  `emulators` runs them).
