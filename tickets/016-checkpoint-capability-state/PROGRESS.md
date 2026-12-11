# 016 - Progress

- State: code and tests done; branch CI next, then merge.
- Decision 2026-12-11-016 (Henry: A): `Endpoint::new` returns
  `Result<Endpoint, Error>` and rejects `checkpoint` with `EMU029`
  (`capability 'checkpoint' is offered but the endpoint does not implement it`).
  `NOT_IMPLEMENTED` lists the rejected capabilities.
- Tests: `bridge/tests/protocol.rs` `new_rejects_the_checkpoint_capability`,
  `new_accepts_implemented_capabilities`,
  `checkpoint_offered_only_by_the_engine_gives_p0009`.
- Local: `cargo test --workspace --locked --no-fail-fast`: all pass except
  ESP32/STM32 (no emulators here; CI job "Emulators") and AVR
  `elf_device_name_without_nul_is_emu011` (local simavr bridge binary built
  before emu#014; CI builds it fresh).
