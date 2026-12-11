# Third-party components

| Component | Version | Licence | Why |
|---|---|---|---|
| windows-sys | 0.61.2 | MIT OR Apache-2.0 (used under MIT) | Windows only: named pipe server (`CreateNamedPipeW`, `ConnectNamedPipe`, `PeekNamedPipe`) in `bridge/src/transport/pipe.rs` |
| windows-link | 0.2.1 | MIT OR Apache-2.0 (used under MIT) | Windows only: dependency of windows-sys |
| miniz_oxide | 0.9.1 | MIT OR Zlib OR Apache-2.0 (used under MIT) | `bridge/src/upload/`: zlib compression of the image for `FLASH_DEFL_DATA` of the ESP ROM bootloader (emu#023); same format esptool sends |
| adler2 | 2.0.1 | 0BSD OR MIT OR Apache-2.0 (used under MIT) | dependency of miniz_oxide (Adler-32 of the zlib stream) |

Otherwise only the Rust standard library. MD5 for the upload check is own
code (`bridge/src/upload/md5.rs`). Every new package gets a row with
reason and licence. Allowed licences: [deny.toml](deny.toml).

## External programs (not part of this repository)

Run or linked by the adapters, never committed. Downloaded with
`scripts/fetch.sh` (pinned SHA-256) into `downloads/`. Licences from
[docs/PLAN.md](docs/PLAN.md#licences-and-hygiene); `verify` = not yet confirmed
by a human against the upstream licence text. Checked by `mspice-emu-hygiene`
(HYG007, HYG009).

Column "Used as" says per row whether this project ships the program. The
release package of emu#018 (`scripts/package.sh`, [docs/PACKAGE.md](docs/PACKAGE.md))
ships the rows marked "shipped in the package", with licence texts in
`licenses/` and the complete source as `mspice-emu-<version>-source.zip`;
everything else is fetched and built locally. Shipping follows the
licence and link matrix of decision
[2026-12-09-008](decisions/closed/2026-12-09-008-rtl-licence-ci-finish.md)
point 1. `mspice-rtl` (Verilator model plus `fpga/driver.cpp`) is never
shipped.

| Program | Version | Licence | Used as | Obtained by |
|---|---|---|---|---|
| QEMU (Espressif fork) | `esp-develop-9.2.2-20261109` source (SHA-256 `8de22e32eccaccfdc4c3429abf9a3a546c76120fcf129ee8d66a75383e33bdc4`) | GPL-2.0, per file `verify` (some files GPL-2.0-only) | child process `downloads/esp32/qemu/bin/qemu-system-xtensa`, built with the patches and hooks in `qemu/`; shipped in the package (`emulators/esp32/qemu/`, built on Ubuntu 22.04 with `--without-default-features`, without firmware blobs), with GPL text and source; Windows package: `qemu-system-xtensa.exe` cross-built with MinGW-w64 (same source, hooks and patches, also `--disable-fdt`) | `scripts/fetch-esp32.sh`; Windows: `scripts/build-qemu-windows.sh` |
| ESP32-S3 ROM image (`pc-bios/esp32s3_rev0_rom.bin` in the QEMU source) | as QEMU | Espressif, redistribution terms `verify` | loaded by QEMU at start; never committed; not shipped: fetched and built locally | `scripts/fetch-esp32.sh` (inside the QEMU source) |
| ESP32 ROM images (`pc-bios/esp32-v3-rom.bin`, SHA-256 `9115bbcd03da9f54d3baca5ad94d588a43da54ed332347137ba3dc9010df258b`; `pc-bios/esp32-v3-rom-app.bin`, SHA-256 `6d3240e7cdb1ec9c1d683515e0a8578e9fb8ece3e7736cb9a996512c656e8442`; QEMU tag `esp-develop-9.2.2-20261109`) | as QEMU | Espressif, redistribution terms `verify` (same open question as the ESP32-S3 ROM) | loaded by QEMU at start of target `esp32` (`-L downloads/esp32/rom`); never committed; not shipped: fetched locally | `scripts/fetch-esp32-rom.sh` (run by `scripts/fetch-esp32.sh`) |
| ESP-IDF | `v6.1.1` (SHA-256 `07572e75dd4ea96aea493af1614f3314ea90c5e205259b485d2c809e8d45986d`) | Apache-2.0, components `verify` | build system and libraries for the example firmware (`scripts/build-examples-esp32.sh`); parts end up only in built firmware under `downloads/`; not shipped: fetched and built locally | `scripts/fetch-esp32.sh` |
| xtensa-esp-elf (Espressif GCC) | `esp-15.2.0_20251204` x64 Linux (SHA-256 `3d50f5cd5f173acfd524e07c1cd69bc99585731a415ca2e5bce879997fe602b8`) | GCC: GPL-3.0-or-later with GCC Runtime Library Exception `verify`; newlib parts `verify` | compiler for the example firmware; not shipped: fetched and built locally | `scripts/fetch-esp32.sh` |
| Python packages of ESP-IDF | exact versions in `examples/esp32s3/python-requirements.txt` | various (PyPI metadata) `verify` | build tools only, in the venv `downloads/esp32/python`; not shipped: fetched and built locally | `scripts/build-examples-esp32.sh` (pip, PyPI) |
| simavr | 1.7 (tag `v1.7`, SHA-256 `e7b3d5f0946e84fbe76a37519d0f146d162bbf88641ee91883b3970b02c77093`) | GPL-3.0-or-later `verify` (2026-12-08 header scan: all 27 `sim/*.c` GPL-3.0-or-later, `sim/fifo_declare.h` LGPL-2.1-or-later) | linked statically only into `downloads/simavr/mspice-emu-simavr`, built from `simavr/bridge.c`; shipped in the package (`emulators/simavr/mspice-emu-simavr`) under GPL-3.0 terms, with GPL-3.0 text and source | `scripts/fetch-avr.sh` |
| avr-gcc build by Zak Kemble (GCC 15.2.0, Binutils 2.45, AVR-LibC 2.2.1, AVR-GDB 16.3) | `v15.2.0-1` x64 Linux (SHA-256 `d90765e6d975950afa235aa998122f97aae8b00504399068b6c9d0bf4994b0fe`) | GCC: GPL-3.0-or-later with GCC Runtime Library Exception `verify`; Binutils, GDB: GPL-3.0-or-later `verify`; AVR-LibC: modified BSD (3-clause) `verify` | compiler for the example firmware (`scripts/build-examples-avr.sh`); runtime parts end up only in built firmware under `downloads/`; not shipped: fetched and built locally | `scripts/fetch-avr.sh` |
| libelf (system package, e.g. elfutils) | system | elfutils libelf: LGPL-3.0-or-later OR GPL-2.0-or-later `verify` | linked dynamically into `mspice-emu-simavr` (ELF firmware); shipped in the package (`emulators/lib/libelf.so.1`, Ubuntu 22.04 package `libelf1`), with its Debian copyright file and source package | system package manager |
| libgcrypt, libgpg-error (system packages of the build host) | Ubuntu 22.04 packages `libgcrypt20`, `libgpg-error0` (exact versions: `licenses/libs/libraries.md` in the package) | LGPL-2.1-or-later `verify` | loaded by `qemu-system-xtensa` (`--enable-gcrypt`); shipped in the package (`emulators/lib/`), with Debian copyright files and source packages | copied from the build host by `scripts/bundle-libs.sh` |
| zlib (system package of the build host) | Ubuntu 22.04 package `zlib1g` (exact version: `licenses/libs/libraries.md` in the package) | Zlib `verify` | loaded by `qemu-system-xtensa` and libelf; shipped in the package (`emulators/lib/`), with Debian copyright file and source package | copied from the build host by `scripts/bundle-libs.sh` |
| libslirp | `4.8.0` source (`libslirp-v4.8.0.tar.gz` of the GitLab tag, SHA-256 `2a98852e65666db313481943e7a1997abff0183bd9bea80caec1b5da89fda28c`) | BSD-3-Clause `verify` | Windows package only: `libslirp-0.dll` loaded by `qemu-system-xtensa.exe` (the fork compiles `net/slirp.c`; Fedora has no MinGW libslirp, so it is built from source); shipped (`emulators/esp32/qemu/bin/`) with its `COPYRIGHT` and source | `scripts/build-qemu-windows.sh` |
| MinGW-w64 libraries of the Windows QEMU (Fedora 41 packages `mingw64-glib2`, `-libgcrypt`, `-libgpg-error`, `-gettext`, `-pcre2`, `-win-iconv`, `-winpthreads`, `-zlib`) | Fedora 41 container `fedora@sha256:f1a3fab47bcb3c3ddf3135d5ee7ba8b7b25f2e809a47440936212a3a50957f3d`; exact versions: `licenses/qemu-dlls/libraries.md` in the Windows package | per package, all LGPL-2.0-or-later or more permissive (BSD-3-Clause, MIT, Zlib, public domain; gettext's `libintl`: LGPL-2.0-or-later) `verify` | Windows package only: DLLs next to `qemu-system-xtensa.exe`; shipped with the licence files of each package and their Fedora source packages in the source archive (`upstream/windows/`) | `scripts/build-qemu-windows.sh` |
| Renode (portable release with the .NET runtime) | `1.17.1` Linux x64 (SHA-256 `ac94177678f0ad8f76f0a95bb1b8ad666b448d9a71545b1a06c80b3a847f8d9c`), Windows x64 (SHA-256 `226e7f984e9532847733ef3befe11063a225991e6ad7e7c1423d1f59edf2e744`) | MIT; bundled third-party parts (its `licenses/` folder, .NET runtime: MIT) `verify` | child process `downloads/renode/renode`; compiles the own models and endpoint in `renode/` at start; shipped in the package unchanged (`emulators/renode/`, with its `licenses/`) | `scripts/fetch-stm32.sh`, `scripts/fetch-stm32.ps1` |
| Arm GNU Toolchain arm-none-eabi | `15.2.rel1` x86_64 Linux (SHA-256 `597893282ac8c6ab1a4073977f2362990184599643b4c5ee34870a8215783a16`), mingw-w64 x86_64 (SHA-256 `7936cac895611023ffb22a64b8e426098c7104cb689778c1894572ca840b9ece`) | GCC: GPL-3.0-or-later with GCC Runtime Library Exception `verify`; Binutils, GDB: GPL-3.0-or-later `verify`; newlib: BSD-style and others `verify` | compiler for the STM32 example firmware (`scripts/build-examples-stm32.sh`); only `libgcc` ends up in built firmware under `downloads/`; not shipped: fetched and built locally | `scripts/fetch-stm32.sh`, `scripts/fetch-stm32.ps1` |
| Verilator | `5.054` source (tag `v5.054`, SHA-256 `18658731b46922ef660bcb650be0aa503d751e5c17eb9d4644fdfabb11835198`) | LGPL-3.0-only OR Artistic-2.0 `verify`; runtime (`include/verilated*.cpp`) used under the Artistic-2.0 option, compatibility with the GPL-2.0-or-later driver `verify`; generated model code belongs to the design owner `verify` (Verilator docs) | build tool `downloads/verilator/install/bin/verilator` (verilates the user's design); runtime compiled into the driver program `downloads/rtl-cache/<key>/obj/mspice-rtl` built from `fpga/driver.cpp`; the program `mspice-rtl` is never committed or shipped; Verilator itself is shipped in the package (`emulators/verilator/install/`, without `*_dbg` programs), with licence text and source | `scripts/fetch-verilator.sh` (builds from source; C++ compiler, autoconf, flex, bison, perl, python3 from the system) |
| Icarus Verilog | not used | GPL-2.0-or-later `verify` | possible second RTL adapter (event-driven, 4-state), not part of emu#008; not shipped | - |
