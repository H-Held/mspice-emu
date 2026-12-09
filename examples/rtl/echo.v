// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors
//
// echo (emu#008 C9): `out` follows `in` on the rising clock edge.

module echo (
    input  wire clk,
    input  wire in,
    output reg  out
);
    initial out = 1'b0;

    always @(posedge clk) out <= in;
endmodule
