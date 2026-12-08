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
| simavr | 1.7 (tag `v1.7`, SHA-256 `e7b3d5f0946e84fbe76a37519d0f146d162bbf88641ee91883b3970b02c77093`) | GPL-3.0-or-later `verify` (2026-12-08 header scan: all 27 `sim/*.c` GPL-3.0-or-later, `sim/fifo_declare.h` LGPL-2.1-or-later) | linked statically only into `downloads/simavr/mspice-emu-simavr`, built from `simavr/bridge.c` | `scripts/fetch-avr.sh` |
| avr-gcc build by Zak Kemble (GCC 15.2.0, Binutils 2.45, AVR-LibC 2.2.1, AVR-GDB 16.3) | `v15.2.0-1` x64 Linux (SHA-256 `d90765e6d975950afa235aa998122f97aae8b00504399068b6c9d0bf4994b0fe`) | GCC: GPL-3.0-or-later with GCC Runtime Library Exception `verify`; Binutils, GDB: GPL-3.0-or-later `verify`; AVR-LibC: modified BSD (3-clause) `verify` | compiler for the example firmware (`scripts/build-examples-avr.sh`); runtime parts end up only in built firmware under `downloads/` | `scripts/fetch-avr.sh` |
| libelf (system package, e.g. elfutils) | system | elfutils libelf: LGPL-3.0-or-later OR GPL-2.0-or-later `verify` | linked dynamically into `mspice-emu-simavr` (ELF firmware) | system package manager |
| Renode | not pinned yet (emu#007) | MIT, third-party parts `verify` | child process, plugin in `renode/` | `scripts/fetch.sh` (emu#007) |
| Verilator | not pinned yet (emu#008) | LGPL-3.0-only OR Artistic-2.0 `verify` | child process; runtime linked into the `fpga/` driver | `scripts/fetch.sh` (emu#008) |
