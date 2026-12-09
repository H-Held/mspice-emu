# fpga

Driver side of the target `rtl-verilator` (emu#008). Own work
(GPL-2.0-or-later). Nothing here is vendor code; no vendor primitive, IP or
bitstream is used.

| File | Content |
|---|---|
| `driver.cpp` | `main` of the per-design program `mspice-rtl`: drives the clock port in whole ps, applies `in` edges at the next clock edge, reports `out` edges; line protocol of `bridge/src/line_child.rs` on stdin/stdout |

`bridge/src/rtl.rs` builds the program for each design: Verilator pass 1
(`--cc`) gives the port list for the pins check (`EMU023`, `EMU024`), pass 2
(`--cc --exe --build`) compiles the model, `driver.cpp` and the generated
port table `mspice_ports.h` into `downloads/rtl-cache/<key>/obj/mspice-rtl`.
The Verilator runtime compiled into it is used under its Artistic-2.0 option
(`THIRD_PARTY.md`).
