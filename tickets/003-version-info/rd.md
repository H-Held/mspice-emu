# 003 - Version info for compatibility checks

- Status: in-progress
- Difficulty: easy (one flag, three constants, one README table)
- Task: EMU-06
- Requested by: Henry
- Locked by: DennisPockrandt
- Base: dev
- Branch: ticket/003-version-info
- Merge into: dev
- Needs: MSpice#004: protocol draft merged on MSpice dev (`docs/protocol/DRAFT.md` names the protocol version number and its field names)
- Related: emu#004, MSpice `docs/VERSIONING.md`
- Decision: none
- Version impact: Y

## Goal

mspice-studio runs `mspice-emu --version --json` and compares emu version and
protocol version with its own table. No text parsing, no handshake needed just
to learn the version.

## Requirements

- R1: `mspice-emu --version --json` prints exactly one line to stdout, exit 0:
  `{"name":"mspice-emu","version":"<X.Y.Z>","protocol":{"min":<N>,"max":<M>}}`.
  Key order fixed. `version` is the crate version (`CARGO_PKG_VERSION`).
  `protocol` min and max are integers from the draft (`protocol = N`). Field
  names and numbers follow `DRAFT.md` if it differs. While no number is fixed
  there: `0` for both, meaning draft `(assumed)`.
- R2: `mspice-emu --version` stays `mspice-emu <X.Y.Z>`. `--help` lists
  `--version [--json]`.
- R3: `--json` without `--version`, or other extra arguments, fail with
  `EMU006`, exit 2, stdout empty. Texts: `error EMU006: unknown command
  '--json'; see 'mspice-emu --help'` and `error EMU006: unexpected argument
  '<arg>'; see 'mspice-emu --help'`. Output that cannot be written: `EMU007`,
  no panic.
- R4: One source for the numbers: `bridge::version` with `EMU_VERSION`,
  `PROTOCOL_MIN`, `PROTOCOL_MAX`. Emu#004 uses them in `hello`. No second copy.
- R5: `README.md` has the compatibility table required by MSpice
  `docs/VERSIONING.md`: columns `mspice-emu | protocol`. A test compares the
  table row of the current version with R4 and fails with `README
  compatibility table says '<table>', code says '<code>'`.
- R6: `cli/README.md` documents the JSON as the contract for Studio. Adding a
  key is Z. Removing or renaming a key is Y before 1.0, X after.

## Edge cases and errors

- `PROTOCOL_MIN > PROTOCOL_MAX` does not compile (const assertion).
- Output is valid JSON, no trailing spaces, one `\n`.
- `--json --version` (wrong order): R3 error `unknown command '--json'`.

## Affected areas

- `bridge/src/version.rs` (new), `bridge/src/lib.rs`, `cli/src/commands.rs`,
  `cli/tests/cli.rs`, `cli/README.md`, `README.md`, `CHANGELOG.md`.

## Out of scope

- `list-targets --json` (Studio reads targets later, own ticket).
- Handshake, protocol messages (emu#004).
- Git commit hash in the output (breaks reproducible builds).

## Decisions and assumptions

- 2026-12-03: JSON via `--version --json`, as `mspice --version --json` in
  MSpice `VERSIONING.md`. Same style for all parts.
- 2026-12-03: `protocol` as `{min,max}` because `hello` sends the supported
  range. (assumed)
