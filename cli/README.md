# cli

Command line tool `mspice-emu`. Licence: GPL-2.0-or-later.

```sh
cargo run --release --locked -p mspice-emu -- list-targets
cargo run --release --locked -p mspice-emu -- demo
```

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
