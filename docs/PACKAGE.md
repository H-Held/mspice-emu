# Package layout

emu#018 (in progress). How the package is built and how `mspice-emu` finds
its emulator programs.

## Program lookup (R7)

`mspice-emu` looks for every emulator file first next to its own program,
then in the repository:

1. Package: `<folder of mspice-emu>/emulators/<path>`
2. Development: `downloads/<path>`, relative to the working directory (the
   repository root, as filled by the `fetch` and `build` scripts)

`<path>` is the same in both layouts:

| Target | `<path>` |
|---|---|
| `atmega328p` | `simavr/mspice-emu-simavr` |
| `esp32s3` | `esp32/qemu/bin/qemu-system-xtensa`, `esp32/qemu/share/qemu/` |
| `stm32f4`, `stm32g0` | `renode/renode` (`renode.exe` on Windows), `renode/Renode.deps.json` |
| `rtl_verilator` | `verilator/install/bin/verilator`, `verilator/install/.mspice-sha256`; driver source: package `emulators/fpga/driver.cpp`, repository `fpga/driver.cpp` |

Error texts (`EMU008`) name the development path and its fetch script.

Built RTL models (`rtl_verilator`): in a package they go to the user cache
folder `rtl-cache/` (Linux `$XDG_CACHE_HOME/mspice-emu`, else
`~/.cache/mspice-emu`; Windows `%LOCALAPPDATA%\mspice-emu\cache`; macOS
`~/Library/Caches/mspice-emu`), because the program folder may be read-only.
In the repository they stay in `downloads/rtl-cache/`.

## ESP32-S3 ROM (R10)

The package does not ship the ESP32-S3 ROM image `esp32s3_rev0_rom.bin`
until its redistribution terms are settled (Henry, 2026-12-09). `mspice-emu`
takes it, in this order, and checks every source against the SHA-256 pinned
in `bridge/src/rom.rs`
(`b5c7090cc22efce51c1323cef31ca96fcd673a5b1d1b1017e219d393f2659913`):

1. `ESP32S3_ROM_PATH=<file>` (offline use, CI): checked, then copied into
   the cache.
2. The QEMU build: `esp32/qemu/share/qemu/` (repository build of
   `scripts/build-qemu.sh`).
3. The cache: `<cache folder>/rom/` (folder as for `rtl-cache/` above).
4. A download on the first `esp32s3` start from the QEMU source tag that
   `scripts/build-qemu.sh` builds:
   <https://raw.githubusercontent.com/espressif/qemu/esp-develop-9.2.2-20261109/pc-bios/esp32s3_rev0_rom.bin>
   with the system `curl`, into a temporary file, moved into the cache only
   after the hash check. Parallel starts end with one complete ROM.

Network error or wrong hash: `error EMU028: ESP32-S3 ROM
'esp32s3_rev0_rom.bin' not available: <cause>; copy it to '<cache>/rom' or
set ESP32S3_ROM_PATH`. The run stops.

The download goes away once the licence question is settled and the ROM is
shipped in the package.

## System requirement of `rtl_verilator` (R9)

On Linux, `rtl_verilator` needs `perl`, `make` and `g++` in `PATH`:
Verilator's `bin/verilator` is a Perl script and builds the model program
`mspice-rtl` with make and the C++ compiler it was built with. Without one
of them `list-targets` shows `needs <programs>` (for example
`needs perl, make, g++`) and a start stops with `EMU009 cannot start
'<program>': not found in PATH; target 'rtl_verilator' needs perl, make and
g++`. Other targets work.

## Building the package (R1, R3, R5, R6)

Linux x86_64: fill `downloads/` (`scripts/fetch-avr.sh`,
`scripts/build-qemu.sh`, `scripts/fetch-stm32.sh`,
`scripts/fetch-verilator.sh` and the three `scripts/build-examples-*.sh`),
commit, then run `scripts/package.sh`. It stops on a dirty tree, on a
`v<version>` tag that does not match `Cargo.toml`, and on a missing input
(`package: missing downloads/<file>; run scripts/<script>`). Output in
`dist/`:

- `mspice-emu-<version>-x86_64-unknown-linux-gnu.zip`, one folder of that
  name:

  | Path | Content |
  |---|---|
  | `mspice-emu` | the program |
  | `emulators/` | layout of the table above; QEMU data without the Espressif ROM images (R10), Renode portable as fetched, Verilator install without `*_dbg` programs |
  | `examples/<target>/` | built example firmware (`*.elf`, `*.hex`, `*.bin`; no build folders) |
  | `licenses/` | licence texts, `README.md` (part, licence, text), `SOURCE.md` (source and written offer) |
  | `emulators/lib/` | libraries the programs load beyond glibc, libstdc++ and libgcc (R8) |
  | `manifest.json` | `name`, `version`, `platform`, and `path`, `sha256`, `size` of every other file (R6) |
  | `LICENSE`, `THIRD_PARTY.md`, `README.md`, `CHANGELOG.md` | copies from the repository |

- `mspice-emu-<version>-source.zip`: `mspice-emu/` (the repository at
  `HEAD`, `git archive`) and `upstream/` (the pinned QEMU, simavr and
  Verilator source archives) (R3).
- `SHA256SUMS`: one line per archive.

Never in an archive: `mspice-rtl` and `downloads/rtl-cache/` (R5),
compilers, ESP-IDF. Same commit and inputs give the same bytes (sorted
entries, time stamps from the commit time, modes 755 or 644).

## Ubuntu 22.04 and bundled libraries (R8)

The package is built on Ubuntu 22.04 (the oldest supported glibc: programs
built on a newer system need a newer glibc). Build host tools: `patchelf`,
`dpkg-query`, and `deb-src` entries in the apt sources (library sources).

- QEMU is configured with `--without-default-features` and only TCG,
  gcrypt and slirp (`scripts/build-qemu.sh`). Measured 2026-12-11 on Ubuntu
  22.04: it loads libgcrypt, libgpg-error and zlib besides glibc (the default
  build about 100 libraries) and starts with only the ROM folder.
- `scripts/bundle-libs.sh` (called by `package.sh`) copies every library an
  ELF program of the package loads (`ldd`), except glibc, libstdc++ and
  libgcc, into `emulators/lib/`, sets the run path `$ORIGIN/<path to
  emulators/lib>` on the programs and `$ORIGIN` on the libraries
  (`patchelf`), and writes per library the Debian `copyright` file and a row
  in `licenses/libs/libraries.md`. Renode is left as fetched (it brings its
  own runtime).
- `package.sh` puts the Debian source packages of these libraries
  (`apt-get source --download-only`) into `upstream/libs/` of the source
  archive.

Checked 2026-12-11 in a fresh `ubuntu:22.04` container: the bundled QEMU
loads `libgcrypt.so.20`, `libgpg-error.so.0` and `libz.so.1` from
`emulators/lib/` (`LD_DEBUG=libs`).

## Windows x86_64 package (R1, R8)

Content per the R1 table: `mspice-emu.exe`, QEMU (`esp32s3`), Renode
portable (`stm32f4`, `stm32g0`) and the example firmware of these targets.
Not on Windows: simavr (`atmega328p`) and Verilator (`rtl_verilator`,
emu#019).

1. Linux (with Docker): `scripts/build-qemu-windows.sh` cross-builds
   `qemu-system-xtensa.exe` with MinGW-w64 in a pinned Fedora 41 container,
   from the same source, hooks and patches as `scripts/build-qemu.sh`
   (`MSPICE_QEMU_CROSS`; also `--disable-fdt`, no device trees for
   xtensa). Fedora has no MinGW libslirp: it is built from its pinned
   source release. Output `downloads/esp32/qemu-win/`: `bin/` with the
   program and every DLL it loads (transitively, `objdump -p`), `share/`,
   `licenses/` (QEMU texts, `libraries.md` with DLL, package, version and
   licence, the licence files of each package), and
   `downloads/esp32/qemu-win-sources/` (libslirp and the Fedora source
   packages of the DLLs). `scripts/package.sh` puts these sources into
   `upstream/windows/` of the source archive: the Windows package points to
   the same source archive.
2. Windows: copy `downloads/esp32/qemu-win/` and the built examples
   (`downloads/examples/esp32s3/`, `stm32/f4/`, `stm32/g0/`) from the Linux
   build, run `scripts\fetch-stm32.ps1` (Renode for Windows), commit state
   clean, then `scripts\package.ps1`. Output `dist\` :
   `mspice-emu-<version>-x86_64-pc-windows-msvc.zip` (same layout as Linux,
   `licenses/qemu-dlls/` for the DLLs, `manifest.json`) and its line in
   `SHA256SUMS`. Zip and manifest: `scripts/package_zip.py`, as on Linux.

The DLLs sit next to `qemu-system-xtensa.exe` (Windows loads DLLs from the
program folder first), so no `PATH` change is needed. On Windows the
program name is `qemu-system-xtensa.exe` and QEMU's log goes to `NUL`
(`/dev/null` does not exist there).

Checked 2026-12-11 under Wine 10 on Linux (no Windows machine at hand):
`mspice-emu.exe list-targets` (built for `x86_64-pc-windows-gnu`) in the
package layout shows `esp32s3 available`; the cross-built QEMU with only its
bundled DLLs boots the `blink` example in the ESP32-S3 machine with the
bridge object and reports the first ROM UART byte on its line protocol.
A run on real Windows comes with the CI job (`tickets/018-prebuilt-emulators/package-job.yml`).
