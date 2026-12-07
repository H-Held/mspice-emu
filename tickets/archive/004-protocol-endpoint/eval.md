# 004 - E0 protocol endpoint in bridge - Eval

## Setup

Rust 1.100.0, `cargo-deny` 0.22.2. `cargo build --release --locked`. Endpoint:
`target/release/mspice-emu serve --target scripted --listen tcp:127.0.0.1:0
--encoding json` (port printed on stdout as `listening on <addr>`). Test
client: tests in `bridge/tests/protocol.rs`. Every step has a timeout of 10 s.
Draft: `docs/protocol/DRAFT.md` of MSpice, version from the `Needs`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `cargo test -p mspice-emu-bridge --release --locked --test protocol roundtrip` | all 13 messages, CBOR and JSON, every draft example round-trips |
| C2 | R1 | negative | same test target, `decode_rejects`: message with missing required field, wrong type, unknown message name | exact draft error code and text per case; decoder state unchanged |
| C3 | R2 | positive | `cargo test -p mspice-emu --release --locked --test serve transports` | handshake works over TCP, Unix socket (Linux, macOS), named pipe (Windows); other cases say "not run" |
| C4 | R2 | negative | `mspice-emu serve --target scripted --listen tcp:0.0.0.0:5000` | exit 2; stderr `error EMU006: listen address '0.0.0.0:5000' is not a loopback address`; stdout empty |
| C5 | R3 | positive | client: `hello`, `pinmap`, `advance` to 3000000 ps on the demo script | four `edge` events at 1000000, 1500000, 2000000, 2000000 ps (last two in script order), early `stopped` messages as the draft defines, final `stopped` at 3000000; times exact |
| C6 | R3 | negative | client: `advance` to a time below the current time | exact draft error text, accepted time unchanged, next valid `advance` works |
| C7 | R4 | positive | `--test protocol errors_have_exact_text` | wrong version names both ranges; unknown pin; frame of max size accepted |
| C8 | R4 | negative | client: frame one byte over the maximum; truncated frame; silent client | oversized and malformed: exact code/text and connection state from the draft; silent: timeout error within the draft's timeout plus 1 s; none hangs |
| C9 | R5 | positive | test helper `fake-emulator` (test binary) started by the child helper; client says `bye` | child exits, `ps`/`tasklist` shows no leftover process |
| C10 | R5 | negative | target needing `downloads/x.bin` (absent); program path that does not exist; child exits with code 3 | `error EMU008: target 'fake' needs 'downloads/x.bin'; run scripts/fetch-fake.sh`; `error EMU009: cannot start '<program>': <os error>`; `error EMU010: '<program>' exited with code 3 before the handshake`; exit 1; stdout empty |
| C11 | R5 | negative | client drops the connection during `advance` | endpoint ends, child killed, no leftover process, exit code 1 with a stable error text |
| C12 | R6 | positive | `cargo deny check`; `mspice-emu-hygiene check .` | exit 0; `THIRD_PARTY.md` lists every new crate |
| C13 | R6 | negative | temp copy: `cargo add ciborium -p mspice-emu-bridge`, `cargo deny check licenses` | exit not 0; `ciborium` rejected |
| C14 | R7 | positive | `grep -n "fn " bridge/tests/protocol.rs` and the client module | client has own rule checks (time order, horizon) |
| C15 | R7 | negative | temp copy: make the endpoint send `edge` after `stopped` | client check fails naming the broken rule |
| C16 | all | positive | `cargo fmt --check`; `cargo clippy --workspace --all-targets --locked -- -D warnings`; `cargo test --workspace --release --locked` | exit 0 |
| C17 | all | negative | temp copy: change one expected time in a test | that test fails on its assertion |

## Required tests

- all

## Done when

- All checks and required tests pass. CI on all three systems after the first
  push, until then "not tested" in `SUMMARY.md`.
