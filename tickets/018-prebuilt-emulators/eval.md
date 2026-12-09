# 018 - Prebuilt emulator package - Eval

## Setup

Fresh Linux x64 VM and fresh Windows x64 VM without the repository, without
network after copying the archive. Linux VM has `perl`, `make` and `g++`
installed (except in C7). Linux VM: Ubuntu 22.04. A copy of the ESP32-S3 ROM lies next to the archive
for `ESP32S3_ROM_PATH` (offline, R10); C13 runs with network.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | run `scripts/package.sh` and `scripts/package.ps1` | one archive per platform, names as in R1 |
| C2 | R2, R10 | positive | unpack on the Linux VM, no network, `ESP32S3_ROM_PATH` set to a copied ROM, run the example of every `available` target | every run passes; no `fetch` script runs, no download |
| C3 | R2, R10 | positive | same on the Windows VM | every `available` target passes |
| C4 | R3 | positive | open `licenses/` and the source archive | licence text for every shipped part; source archive contains QEMU source with `qemu/` patches, simavr source with `simavr/bridge.c`, Verilator source |
| C5 | R5 | negative | search both archives for `mspice-rtl` | not found |
| C6 | R4 | positive | read `THIRD_PARTY.md` | every row has "shipped" yes/no and matches the archive |
| C7 | R9 | negative | Linux VM without `g++` | `rtl_verilator` not `available`, `list-targets` names `g++`; other targets pass |
| C8 | edge | negative | change one byte in the archive, run the check | file named, stop |
| C9 | R7 | positive | start `mspice-emu serve` from the home directory, not the package folder | every `available` target runs its example |
| C10 | R8 | positive | `ldd` on every shipped Linux binary | only glibc, libstdc++, libgcc from the system; everything else from `lib/` |
| C11 | R8 | negative | remove `lib/libglib-2.0.so.0` from the unpacked package, start `esp32s3` | `EMU010` with the loader message, no hang |
| C12 | R6 | positive | compare `manifest.json` with the files | every file listed with the right SHA-256 |
| C13 | R10 | positive | VM with network, empty cache, start `esp32s3` | ROM downloaded, hash checked, file in the cache folder; second start does not download |
| C14 | R10 | negative | offline VM, empty cache, no `ESP32S3_ROM_PATH`, start `esp32s3` | one error line with expected file, network error and the folder for a manual copy; exit 1; other targets still pass |
| C15 | R10 | negative | `ESP32S3_ROM_PATH` to a file with one changed byte | error names expected and found hash; nothing copied into the cache |
| C16 | R10 | negative | cut the download in the middle (kill the process) | no file in the cache folder; next start downloads again |

## Required tests

- all, including `speed_medium`.

## Done when

- All checks pass on both VMs; Windows and macOS CI green.
