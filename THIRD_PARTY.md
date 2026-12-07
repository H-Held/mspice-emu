# Third-party components

| Component | Version | Licence | Why |
|---|---|---|---|
| windows-sys | 0.61.2 | MIT OR Apache-2.0 (used under MIT) | Windows only: named pipe server (`CreateNamedPipeW`, `ConnectNamedPipe`, `PeekNamedPipe`) in `bridge/src/transport/pipe.rs` |
| windows-link | 0.2.1 | MIT OR Apache-2.0 (used under MIT) | Windows only: dependency of windows-sys |

Otherwise only the Rust standard library. Every new package gets a row with
reason and licence. Allowed licences: [deny.toml](deny.toml).

## External programs (not part of this repository)

Run or linked by the adapters, never committed. Downloaded with
`scripts/fetch.sh` (pinned SHA-256) into `downloads/`. Licences from
[docs/PLAN.md](docs/PLAN.md#licences-and-hygiene); `verify` = not yet confirmed
by a human against the upstream licence text. Checked by `mspice-emu-hygiene`
(HYG007, HYG009).

| Program | Version | Licence | Used as | Obtained by |
|---|---|---|---|---|
| QEMU (Espressif fork) | not pinned yet (emu#006) | GPL-2.0, per file `verify` (some files GPL-2.0-only) | child process, patches in `qemu/` | `scripts/fetch.sh` (emu#006) |
| simavr | not pinned yet (emu#005) | GPL-3.0-or-later `verify` | linked only in the `simavr/` program | `scripts/fetch.sh` (emu#005) |
| Renode | not pinned yet (emu#007) | MIT, third-party parts `verify` | child process, plugin in `renode/` | `scripts/fetch.sh` (emu#007) |
| Verilator | not pinned yet (emu#008) | LGPL-3.0-only OR Artistic-2.0 `verify` | child process; runtime linked into the `fpga/` driver | `scripts/fetch.sh` (emu#008) |
