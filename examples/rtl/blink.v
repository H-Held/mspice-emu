// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors
//
// blink (emu#008 R4): `led` toggles on every 1000th rising clock edge.
// At 50 MHz (half period 10000 ps) the edges are at n x 20000000 ps.

module blink (
    input  wire clk,
    output reg  led
);
    reg [9:0] count = 10'd0;

    initial led = 1'b0;

    always @(posedge clk) begin
        if (count == 10'd999) begin
            count <= 10'd0;
            led <= ~led;
        end else begin
            count <= count + 10'd1;
        end
    end
endmodule
