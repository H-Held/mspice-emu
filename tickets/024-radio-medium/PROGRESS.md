# 024 - Progress

Updated: 2026-12-11 12:45 UTC

## State

Started. Design fixed (see decisions). No code yet.

## Next step

`bridge/src/radio/` (config parser, physics, medium, trace), then tests,
`docs/radio.md`, CLI `radio check`.

## Decisions and assumptions

- 2026-12-11: Library module `mspice_emu_bridge::radio`, no own process yet.
  Reason: no consumer exists before 025; a process wrapper can call the same
  API later. Additive, no protocol change.
- 2026-12-11: `[radio]` parsed by an own TOML subset reader (std only).
  Reason: repo uses only std; the `toml` crate pulls serde and 5+ crates.

## Ideas

## Rejected approaches

- `toml` crate: many new dependencies for one section.

## Tests

| Command | Result (summary line) |
|---|---|

## Test changes

None.

## Open problems
