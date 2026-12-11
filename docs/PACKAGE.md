# Package layout

emu#018 (in progress). How `mspice-emu` finds its emulator programs.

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
| `rtl_verilator` | `verilator/install/bin/verilator`, `verilator/install/.mspice-sha256` |

Error texts (`EMU008`) name the development path and its fetch script.

Built RTL models (`rtl_verilator`): in a package they go to the user cache
folder `rtl-cache/` (Linux `$XDG_CACHE_HOME/mspice-emu`, else
`~/.cache/mspice-emu`; Windows `%LOCALAPPDATA%\mspice-emu\cache`; macOS
`~/Library/Caches/mspice-emu`), because the program folder may be read-only.
In the repository they stay in `downloads/rtl-cache/`.
