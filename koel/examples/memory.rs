//! 4 × 8-bit memory: one synchronous write port, one combinational read port.
use koel::prelude::*;

#[koel::module]
pub fn memory(clk: Clock, we: Signal<1>, waddr: Signal<2>, wdata: Signal<8>, raddr: Signal<2>) -> Signal<8> {
    let spec = RegSpec::new(clk);
    let words: Vec<Signal<8>> = (0..4)
        .map(|i| reg(&spec, wdata).enable(we & waddr.eq(constant(i))).named(&format!("mem_{i}")))
        .collect();
    let lo = mux(raddr.bit(0), words[1], words[0]);
    let hi = mux(raddr.bit(0), words[3], words[2]);
    let rdata = mux(raddr.bit(1), hi, lo);
    rdata
}

/// Write every word, read them back, check a write with `we` low changes nothing.
pub fn check() {
    dut!(dut = memory);
    dut.set("we", 1);
    for addr in 0..4u64 {
        dut.set("waddr", addr);
        dut.set("wdata", 0x10 + addr);
        dut.step();
    }
    dut.set("we", 0);
    dut.set("wdata", 0xff);
    dut.step();
    for addr in 0..4u64 {
        dut.set("raddr", addr);
        dut.eval();
        assert_eq!(dut.get("out"), 0x10 + addr);
    }
}

#[allow(dead_code)]
fn main() {
    print!("{}", memory::circuit().to_verilog());
    check();
    println!("// simulation passed");
}
