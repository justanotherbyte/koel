// Stands in for a PLL: one output at half the input rate, and one at the same rate.
module pll (
    input            clk_in,
    input            rst,
    output reg       clk_half,
    output           clk_same,
    output reg [3:0] count
);
    assign clk_same = clk_in;
    always @(posedge clk_in) begin
        clk_half <= rst ? 1'b0 : ~clk_half;
        count <= rst ? 4'd0 : count + 4'd1;
    end
endmodule
