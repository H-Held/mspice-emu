# mspice-emu

Firmware-in-the-loop for [MSpice](https://github.com/H-Held/MSpice): runs
microcontroller firmware (ESP32, AVR, STM32) in emulators and couples it to
the circuit simulation over an open protocol.

> Status: early. `mspice-emu serve` speaks the draft protocol (version 0)
> for the scripted test microcontroller (`scripted`) and the AVR target
> `atmega328p` (simavr, Linux). Other targets follow. See
> [docs/PLAN.md](docs/PLAN.md).

## Why a separate repository

The emulators this project builds on (QEMU, simavr) are licensed under the
GPL. Code that links them or is merged into them must be GPL as well. MSpice
itself uses a different licence, so the two only talk over a socket and are
developed in separate repositories.

## Layout

| Folder | Content | Licence |
|---|---|---|
| [bridge/](bridge/) | Target list, adapter interface, scripted test microcontroller, simavr adapter, draft protocol endpoint (encoding, session, transports) | GPL-2.0-or-later |
| [cli/](cli/) | Command line tool `mspice-emu` | GPL-2.0-or-later |
| [qemu/](qemu/) | Device hooks for the Espressif QEMU fork (ESP32) | GPL-2.0-or-later |
| [simavr/](simavr/) | Bridge program for simavr (AVR) | GPL-3.0-or-later |
| [renode/](renode/) | Renode platforms and endpoint (STM32) | GPL-2.0-or-later |
| [fpga/](fpga/) | Driver program for Verilator models of RTL designs (`rtl_verilator`) | GPL-2.0-or-later |
| [examples/](examples/) | Test firmware | GPL-2.0-or-later |
| [scripts/](scripts/) | `fetch.sh`/`fetch.ps1`: downloads with pinned SHA-256 into `downloads/`; per target: `fetch-avr.sh`/`fetch-avr.ps1`, `build-examples-avr.sh` | GPL-2.0-or-later |
| [tools/hygiene/](tools/hygiene/) | Licence hygiene check `mspice-emu-hygiene`, runs in `cargo test` | GPL-2.0-or-later |

The protocol specification lives in the MSpice repository so that other
emulators and hardware adapters can implement it under any licence.

Package layout and program lookup: [docs/PACKAGE.md](docs/PACKAGE.md).

## Compatibility

Protocol versions this release speaks (MSpice `docs/VERSIONING.md`). Protocol
0 is the draft in MSpice `docs/protocol/DRAFT.md`. Machine-readable:
`mspice-emu --version --json`.

| mspice-emu | protocol |
|---|---|
| 0.0.0 | 0 |

## Licence

GPL-2.0-or-later (see [LICENSE](LICENSE)), except `simavr/`, which is
GPL-3.0-or-later (see [simavr/LICENSE](simavr/LICENSE)). The software is
provided without warranty; the authors accept no liability for its use.

## Contributing

Same rules as MSpice: positive and negative tests for every change, English,
commits signed off with `git commit -s`. See [AGENTS.md](AGENTS.md), [workflow](docs/WORKFLOW.md),
[product plan](docs/PRODUCT_PLAN.md), [tickets](tickets/README.md).
