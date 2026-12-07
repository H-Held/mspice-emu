# cli

Command line tool `mspice-emu`. Licence: GPL-2.0-or-later.

```sh
cargo run --release --locked -p mspice-emu -- list-targets
cargo run --release --locked -p mspice-emu -- demo
cargo run --release --locked -p mspice-emu -- serve --target scripted --encoding json
```

## serve

`mspice-emu serve --target <id> [--listen <address>] [--encoding cbor|json]`
serves one engine over the draft protocol (MSpice `docs/protocol/DRAFT.md`,
version 0), then exits.

- Address: `tcp:127.0.0.1:<port>`, `tcp:[::1]:<port>` (loopback only),
  `unix:<path>` (not Windows), `pipe:<name>` (Windows, `\\.\pipe\<name>`).
  Default `tcp:127.0.0.1:0` (free port). Encoding default: `cbor`.
- Stdout: one line `listening on <address>` with the bound address.
- Exit 0 after `bye` `done`. Exit 1 with `error <Pxxxx>: <text>` on a
  protocol error (sent or received), `EMU027` if the client closes without
  `bye`.

## Version as JSON (contract for mspice-studio)

`mspice-emu --version --json` prints exactly one line to stdout, exit 0:

```json
{"name":"mspice-emu","version":"0.0.0","protocol":{"min":0,"max":0}}
```

- Key order is fixed: `name`, `version`, `protocol` (`min`, `max`).
- `version`: crate version. `protocol`: supported co-simulation protocol
  versions (integers), from `bridge/src/version.rs`.
- Adding a key: Z. Removing or renaming a key: Y before 1.0, X after.

## Targets

Only the scripted test microcontroller can be started. All other targets are
planned.

| Code | Meaning | Exit code |
|---|---|---|
| `EMU001` | Unknown target | 1 |
| `EMU002` | Target is planned and cannot be started yet | 1 |
| `EMU003` | Unknown pin | 1 |
| `EMU004` | Time goes backwards | 1 |
| `EMU005` | Invalid script | 1 |
| `EMU006` | Wrong arguments | 2 |
| `EMU007` | Output cannot be written | 1 |
| `EMU008` | Target needs a downloaded file that is missing | 1 |
| `EMU009` | Emulator program cannot be started | 1 |
| `EMU010` | Emulator program exited before the handshake | 1 |
| `EMU027` | Client closed the connection without `bye` | 1 |
| `P0001` to `P0013` | Protocol error (texts: MSpice `docs/protocol/DRAFT.md`) | 1 |

`EMU006` also covers listen addresses: `listen address '<addr>' is not a
loopback address`, `cannot listen on '<address>': <os error>` (exit 2).
Reserved: `EMU011` to `EMU026` for emu#005 to emu#008.
