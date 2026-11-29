# bridge

Rust library `mspice-emu-bridge`. Licence: GPL-2.0-or-later. Only the Rust
standard library.

- **Now:** target list, time and pin types, adapter interface (`Adapter`),
  scripted test microcontroller. Error codes: [cli/README.md](../cli/README.md).
- **Later, stage E0 in [docs/PLAN.md](../docs/PLAN.md):** frame encoding (CBOR,
  JSON lines for debugging), transports (TCP, Unix socket, Windows named pipe).
  MSpice SIL-00 defines the protocol first.
- **New microcontroller:** one entry in `src/target.rs` plus one adapter.
- **Time:** integer picoseconds, internal only. One 16 MHz AVR cycle is exactly
  62500 ps.
