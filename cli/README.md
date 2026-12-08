# cli

Command line tool `mspice-emu`. Licence: GPL-2.0-or-later.

```sh
cargo run --release --locked -p mspice-emu -- list-targets
cargo run --release --locked -p mspice-emu -- demo
cargo run --release --locked -p mspice-emu -- serve --target scripted --encoding json
```

## serve

`mspice-emu serve --target <id> [--firmware <file>] [--listen <address>] [--encoding cbor|json]`
serves one engine over the draft protocol (MSpice `docs/protocol/DRAFT.md`,
version 0), then exits.

- `--firmware`: Intel HEX or ELF; needed by `atmega328p`. Run from the
  repository root (the bridge program is `downloads/simavr/mspice-emu-simavr`).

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

`scripted` (built in) and `atmega328p` (simavr, after `sh scripts/fetch-avr.sh`)
can be started. `list-targets` status: `available`, `not built` (fetch script
not run) or `planned`. All other targets are planned.

### atmega328p (emu#005)

```sh
sh scripts/fetch-avr.sh            # simavr 1.7, avr-gcc 15.2.0; builds the bridge program
sh scripts/build-examples-avr.sh   # blink, pwm, adc, uart_echo into downloads/examples/avr/
cargo run --release --locked -p mspice-emu -- serve --target atmega328p \
    --firmware downloads/examples/avr/blink.hex --encoding json
```

- 16 MHz, `resolution_ps` 62500 (1 CPU cycle). Pins `PB0`-`PB5`, `PC0`-`PC5`,
  `PD0`-`PD7`; modes `out` and `in` on every pin, `adc` on `PC0`-`PC5`.
- Capabilities `sample` (ADC, AVcc = 5.0 V, result `floor(V * 1024 / 5)`,
  saturated to 0 and 1023) and `uart` (USART0: TX `PD1`, RX `PD0`; `baud` is
  the real rate `1e12 / bit time`, rounded, e.g. 9615 for `UBRR0` = 103).
- No `pwm` message: timer PWM is reported as `edge` events.
- Linux or WSL only (simavr build).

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
| `EMU011` | Firmware missing, not a valid AVR image, or for another chip | 1 |
| `EMU012` | ADC channel without mapped node (run stops, connection closed without `bye`) | 1 |
| `EMU013` | Warning: UART byte dropped, receiver disabled | - |
| `EMU014` | Warning: firmware changed an unmapped pin (once per pin) | - |
| `EMU015` | Emulator program reported an internal error | 1 |
| `EMU027` | Client closed the connection without `bye` | 1 |
| `P0001` to `P0013` | Protocol error (texts: MSpice `docs/protocol/DRAFT.md`) | 1 |

`EMU006` also covers listen addresses: `listen address '<addr>' is not a
loopback address`, `cannot listen on '<address>': <os error>` (exit 2).
`EMU006` also covers `target '<id>' needs '--firmware <file>'` (exit 2).
Reserved: `EMU016` to `EMU026` for emu#006 to emu#008.
