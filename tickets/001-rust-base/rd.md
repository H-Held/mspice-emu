# 001 - Rust base

- Status: in-progress
- Difficulty: medium (new workspace, small API, strict licences)
- Task: E0 (preparation only, E0 stays open)
- Requested by: Henry
- Locked by: none (no lock: the remote has no branches yet)
- Base: dev
- Branch: ticket/001-rust-base
- Merge into: dev
- Needs: none
- Related: MSpice#004
- Decision: none (Henry, 2026-11-29)
- Version impact: Y

## Goal

Buildable Rust workspace with target list, adapter interface and a scripted test
microcontroller. Emulators and the protocol connect to it later.

## Requirements

- R1: `bridge/` (`mspice-emu-bridge`) has one target list: `scripted`
  (available), `esp32s3`, `atmega328p`, `stm32f4`, `stm32g0` (planned). Unknown
  target: `EMU001`. Planned target: cannot be started, `EMU002`.
- R2: Adapter trait with pins, current time, pin level and `advance`. `advance`
  stops exactly at the requested time or at the first event, whichever comes
  first. Events come in order. Time is in integer picoseconds. Unknown pin:
  `EMU003`. Time backwards: `EMU004`. Both leave the state unchanged.
- R3: The scripted microcontroller reads a text script. Invalid script:
  `EMU005` with line number and reason.
- R4: `cli/` (`mspice-emu`) has `list-targets` and `demo [--target <id>]`. Wrong
  arguments: `EMU006`, exit code 2. Other errors: exit code 1. Errors go to
  stderr, stdout stays empty for `EMU001` to `EMU006`. Output that cannot be
  written: `EMU007`, no panic.
- R5: Only the Rust standard library. `cargo deny check` passes and rejects
  crates available only under Apache-2.0, for example `ciborium`.
- R6: Format, lints and tests pass. CI runs them on Windows, Linux and macOS,
  and `cargo deny check` once, all with fixed versions.

## Edge cases and errors

- Event exactly at the requested time: the event is reported first. The next
  `advance` to the same time reports that the time was reached.
- Several events at the same time: one per call, in script order.
- `advance` to the current time is allowed.
- Arguments that are not valid Unicode: `EMU006`, no panic.

## Affected areas

- `Cargo.toml`, `Cargo.lock`, `deny.toml`, `THIRD_PARTY.md`, `bridge/`, `cli/`,
  `.github/workflows/rust.yml`, `README.md`, `.gitignore`.

## Out of scope

- Network protocol, QEMU, simavr, Renode, example firmware, `main`.

## Decisions and assumptions

- 2026-11-29: picoseconds in 64 bits. One 16 MHz AVR cycle is exactly 62500 ps,
  nanoseconds would not be exact. Range about 213 days. Internal only; SIL-00
  decides the protocol unit.
- 2026-11-29: `--target` in `demo`, so unknown and planned targets can be
  checked in the CLI.
- 2026-11-29: crate version `0.0.0`, because Henry decides the first release.
