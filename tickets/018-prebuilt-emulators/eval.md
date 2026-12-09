# 018 - Prebuilt emulator package - Eval

## Setup

Fresh Linux x64 VM and fresh Windows x64 VM without the repository, without
network after copying the archive. Linux VM has `perl`, `make` and `g++`
installed (except in C7). Linux VM: Ubuntu 22.04.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | run `scripts/package.sh` and `scripts/package.ps1` | one archive per platform, names as in R1 |
| C2 | R2 | positive | unpack on the Linux VM, no network, run the example of every `available` target | every run passes; no `fetch` script runs |
| C3 | R2 | positive | same on the Windows VM | every `available` target passes |
| C4 | R3 | positive | open `licenses/` and the source archive | licence text for every shipped part; source archive contains QEMU source with `qemu/` patches, simavr source with `simavr/bridge.c`, Verilator source |
| C5 | R5 | negative | search both archives for `mspice-rtl` | not found |
| C6 | R4 | positive | read `THIRD_PARTY.md` | every row has "shipped" yes/no and matches the archive |
| C7 | R9 | negative | Linux VM without `g++` | `rtl_verilator` not `available`, `list-targets` names `g++`; other targets pass |
| C8 | edge | negative | change one byte in the archive, run the check | file named, stop |
| C9 | R7 | positive | start `mspice-emu serve` from the home directory, not the package folder | every `available` target runs its example |
| C10 | R8 | positive | `ldd` on every shipped Linux binary | only glibc, libstdc++, libgcc from the system; everything else from `lib/` |
| C11 | R8 | negative | remove `lib/libglib-2.0.so.0` from the unpacked package, start `esp32s3` | `EMU010` with the loader message, no hang |
| C12 | R6 | positive | compare `manifest.json` with the files | every file listed with the right SHA-256 |

## Required tests

- all, including `speed_medium`.

## Done when

- All checks pass on both VMs; Windows and macOS CI green.
