# Product plan

Shared plan for MSpice, mspice-studio, mspice-emu, mspice-eda, `mspice-kicad`.
Same file in every repository and on every permanent branch. Master copy:
MSpice, branch `dev`. Protected file, see [WORKFLOW.md](WORKFLOW.md).

**Product:** mspice-studio is the GUI. MSpice computes the circuit. mspice-emu
simulates different microcontrollers. Together they are the product.

## Parts

| Part | Job | Language | Connection | Licence |
|---|---|---|---|---|
| MSpice | Computes circuits, is the time master. Contains library and CLI | Rust | - | Apache-2.0 + Commons Clause |
| mspice-studio | GUI for circuit simulation, oscilloscope, parts, tests, firmware | Rust, `egui`/`eframe` with `wgpu` | MSpice CLI as its own process (Henry, 2026-12-03). Remote runs by JSON-RPC later. emu as its own process | like MSpice |
| mspice-emu | Runs firmware for ESP32 (QEMU), AVR (simavr), STM32 (Renode). Later FPGA/RTL (Verilator, stage E7) | Rust for bridge and CLI. Emulator adapters in the emulator's language. QEMU devices: C, with Rust through a C ABI | Only the SIL-00 protocol over a socket | GPL, depends on the folder |
| mspice-eda | Optional KiCad fork | C++ | IPC with `mspice-kicad` | GPLv3 |
| `mspice-kicad` | Connects KiCad and MSpice. Later MCP and AI chat. Repository does not exist yet (D3) | Rust | IPC and JSON-RPC | Proposal: like MSpice (D3) |

D numbers: [open questions](https://github.com/H-Held/MSpice/blob/dev/docs/OPEN_QUESTIONS.md).

## Rules

- **Usable without the fork.** Studio, MSpice and emu are the base product.
  Studio also works without emu, then without firmware simulation.
- **New microcontroller:** one entry in the emu target list plus one emulator
  adapter. No target-specific code in Studio. Studio reads the available
  targets from emu.
- **No duplicate logic.** Studio has no engine or validation logic of its own.
- **Protocol changes** go to `MSpice/docs/protocol/` first.
- **No mixing of MSpice and KiCad code.** Studio and MSpice code (Commons
  Clause) must not be built into or linked with KiCad (GPLv3), not even as a
  DLL. The fork starts Studio as a separate program, or shows data in its own
  thin panel.
- **KiCad core stays C++.** A rewrite would make every KiCad update harder. Own
  logic goes to `mspice-kicad` (Rust, own process). The fork keeps only the
  panel, menu entries and missing IPC calls.
- **Rust where it makes sense,** including the GUI.

## Order

1. Base: rules, emu and Studio Rust workspaces, unmodified fork.
2. Rust takeover (MSpice#002): done 2026-12-02.
3. Studio S1, and the protocol (SIL-00/E0).
4. Engine: ENG-09, ENG-11, SIL-01.
5. emu: AVR (E1), ESP32 (E2), STM32 (E3).
6. Studio S6.
7. Joint release.

- MSpice#002 is done. New feature tickets need no `Needs: MSpice#002`.
- Studio S2 to S5 and all other stages: in the `PLAN.md` files and in
  [TASKS.md](https://github.com/H-Held/MSpice/blob/dev/docs/TASKS.md). Only real
  dependencies block. This order alone does not.

## Acceptance of the whole product

Studio opens the ESP32 example and starts MSpice and emu. Waveforms, pins and
UART are visible.

- **Positive:** values match a CLI run.
- **Negative:** emu missing, wrong protocol version, emu crashes, emu does not
  answer. In each case Studio shows the exact error, does not hang and leaves no
  process behind.

## Installer

- MSpice and Studio together. emu, `mspice-kicad` and eda as separate optional
  components. Each with a fixed version and SHA-256.
- The eda repository contains no MSpice source code, no submodule and no MSpice
  binaries.
- Every part is its own package. The main installer (MSpice and Studio) is
  outside mspice-eda and offers the optional parts by checkbox.
  `mspice-eda/installer/` is only the installer of the optional KiCad fork
  (Henry, 2026-12-03).
- Every part checks the versions of the parts it connects to and names an
  incompatibility in plain words (Henry, 2026-12-03). Rules:
  [VERSIONING.md](https://github.com/H-Held/MSpice/blob/dev/docs/VERSIONING.md).
- Users build no emulator themselves (Henry, 2026-12-09). emu ships QEMU,
  simavr, Renode and Verilator prebuilt with licence texts and source offer
  (emu#018). Only `mspice-rtl` is built on the user's machine, automatically,
  because it depends on the design. RTL on Windows: emu#019.
- **Open:** may all parts ship together (GPL and Commons Clause)? Legal check
  required before the first release. Tracked in the open questions.
