# Changelog

Style: Keep a Changelog. Every entry ends with its version impact: `(X)`, `(Y)`
or `(Z)`. Rules: [docs/WORKFLOW.md](docs/WORKFLOW.md#versions).

## [Unreleased]

### Added

- Shared agent workflow, product plan, ticket and decision system. (Z)
- Rust workspace: target list, adapter interface, scripted test
  microcontroller, `mspice-emu list-targets` and `demo`. (Y)
- Licence hygiene check `mspice-emu-hygiene` (HYG001 to HYG009) in every
  `cargo test`; `scripts/fetch.sh` and `scripts/fetch.ps1` for downloads with
  pinned SHA-256; external programs table in `THIRD_PARTY.md`. (Z)
- `mspice-emu --version --json` (name, version, protocol range) and README
  compatibility table, checked by tests. (Y)
- `mspice-emu serve`: endpoint of the draft protocol 0 (MSpice
  `docs/protocol/DRAFT.md`) for the scripted target over TCP, Unix socket or
  Windows named pipe, CBOR or JSON lines; child process helper (`EMU008` to
  `EMU010`); `EMU027` for a connection closed without `bye`. (Y)
