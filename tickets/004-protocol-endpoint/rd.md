# 004 - E0 protocol endpoint in bridge

- Status: in-progress
- Difficulty: hard (wire format, three transports, time rules, no-hang guarantees)
- Task: E0 (reference endpoint; conformance suite and final protocol stay with MSpice SIL-00)
- Requested by: Henry
- Locked by: DennisPockrandt
- Base: dev
- Branch: ticket/004-protocol-endpoint
- Merge into: dev
- Needs: MSpice#004: protocol draft merged on MSpice dev (`docs/protocol/DRAFT.md`: framing, messages, time model, error codes)
- Related: emu#003, emu#002, MSpice SIL-01
- Decision: none
- Version impact: Y

## Goal

`mspice-emu serve` speaks the draft protocol over a socket and drives the
scripted microcontroller. Studio and MSpice can test against it before any
real emulator exists. Also the shared code for all emulator tickets: child
process start, missing-file error, clean shutdown.

## Requirements

Texts and codes of protocol errors come from `DRAFT.md` verbatim. Local codes
below are new. The draft wins on every conflict.

- R1: `bridge/` encodes and decodes all 13 messages (`hello`, `pinmap`,
  `advance`, `stopped`, `edge`, `pwm`, `pulses`, `sample`, `value`, `uart`,
  `checkpoint`/`restore`, `bye`) in length-prefixed CBOR and in JSON lines.
  Every valid JSON example of `DRAFT.md` round-trips unchanged.
- R2: Transports: TCP on loopback, Unix socket (not Windows), Windows named
  pipe (Windows only). Selected by `--listen tcp:127.0.0.1:<port>`,
  `unix:<path>`, `pipe:<name>`. A non-loopback TCP address: `error EMU006:
  listen address '<addr>' is not a loopback address`, exit 2.
- R3: `mspice-emu serve --target <id> [--listen <spec>] [--encoding cbor|json]`
  runs handshake, `pinmap`, then `advance`/`stopped`/`edge` for the `scripted`
  target with the rules of the draft (never back in time, early stop at the
  first event, events in order). `hello` carries values from `bridge::version`
  (emu#003, or created here in the same shape).
- R4: Every protocol error of `DRAFT.md` (wrong version, unknown pin, time
  before the granted horizon, malformed frame, oversized frame, timeout) gives
  the exact code and text, the connection state the draft names, and never
  hangs. Every read has a timeout from the draft.
- R5: Child process helper for emulator adapters: `error EMU008: target
  '<id>' needs '<path>'; run scripts/fetch-<name>.sh` (missing file, nothing
  started), `error EMU009: cannot start '<program>': <os error>`, `error
  EMU010: '<program>' exited with code <n> before the handshake`. After
  `bye`, closed connection or error the child is killed and waited. No process
  stays behind.
- R6: Dependencies only if needed. Allowed: `cbor4ii` (MIT, verify), a
  Windows API crate for pipes (`windows-sys`, MIT OR Apache-2.0, verify).
  `cargo deny check` passes. `ciborium` stays rejected. Each new crate gets a
  `THIRD_PARTY.md` row. `mspice-emu-hygiene check .` passes.
- R7: Tests use a test client inside `bridge/tests`. Test client and endpoint
  use the same code only for framing, never for rule checks.

## Edge cases and errors

- Client connects and sends nothing: timeout error from the draft, then close.
- Two clients: second gets the draft's error or is refused with `EMU006` text
  `only one client at a time`. (assumed, draft decides)
- Port in use: `error EMU006: cannot listen on '<addr>': <os error>`.
- Frame split over several reads and several frames in one read both work.

## Affected areas

- `bridge/` (protocol, transport, child helper), `cli/` (`serve`),
  `bridge/README.md`, `cli/README.md` (error codes), `THIRD_PARTY.md`,
  `CHANGELOG.md`, `docs/PLAN.md` (message set marked as moved to the draft).

## Out of scope

- Real emulators (emu#005 to #008). Peripheral models (EMU-01 to 04).
- Checkpoint/restore behaviour (E4): messages exist, endpoint answers the
  draft's "not supported" error.
- Conformance suite and final protocol (MSpice SIL-00).

## Decisions and assumptions

- 2026-12-03: all work is against the draft. Final protocol needs Henry's
  decision in MSpice. A draft change means a follow-up ticket here.
- 2026-12-03: local codes `EMU008` to `EMU010` are shared by all emulator
  tickets. Ranges: emu#005 `EMU011` to `EMU014`, emu#006 `EMU015` to `EMU018`,
  emu#007 `EMU019` to `EMU022`, emu#008 `EMU023` to `EMU026`.
