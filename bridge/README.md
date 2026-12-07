# bridge

Rust library `mspice-emu-bridge`. Licence: GPL-2.0-or-later. Rust standard
library only; on Windows also `windows-sys` (named pipes).

- **Model:** target list, time and pin types, adapter interface (`Adapter`),
  scripted test microcontroller. Error codes: [cli/README.md](../cli/README.md).
- **Protocol** (`src/protocol/`): draft protocol version 0 of MSpice
  `docs/protocol/DRAFT.md`. All 13 messages, length-prefixed CBOR and JSON
  lines (own codecs), error texts `P0001` to `P0013` verbatim, endpoint rules
  (`Endpoint`, no I/O: a rejected message changes nothing). The draft wins
  on every conflict.
- **Transports** (`src/transport.rs`): TCP on loopback only, Unix socket (not
  Windows), Windows named pipe (`src/transport/pipe.rs`, the only module with
  `unsafe`).
- **Session** (`src/session.rs`): one client; others get `bye` `P0013`.
  Timeouts `T_HELLO` 5000 ms, `T_FRAME` 1000 ms, `T_BYE` 1000 ms.
- **Child processes** (`src/child.rs`): `require_files` (`EMU008`),
  `ChildProcess::start` (`EMU009`), `wait_ready` (`EMU010`). Drop kills and
  waits: no process stays behind. Shared by all emulator adapters.
- **New microcontroller:** one entry in `src/target.rs` plus one adapter.
- **Time:** integer picoseconds. One 16 MHz AVR cycle is exactly 62500 ps.
- **Tests:** `tests/client/` is an engine-side test client with its own rule
  checks; it shares only framing and codec with the endpoint.
