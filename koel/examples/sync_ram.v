// Behavioral model of a 16 x 8 RAM with a registered read, like an SRAM macro.
// koel never emits this module; simulators read this file, synthesis uses the real cell.
module sync_ram (
    input            clk,
    input            en,
    input            we,
    input      [3:0] addr,
    input      [7:0] din,
    output reg [7:0] dout
);
    reg [7:0] mem [0:15];
    always @(posedge clk) if (en) begin
        if (we) mem[addr] <= din;
        else dout <= mem[addr];
    end
endmodule
