//! 4 × 8-bit memory: one synchronous write port, one combinational read port.
use koel::prelude::*;

#[koel::module]
pub fn memory(
    clk: Clock,
    we: Signal<1>,
    waddr: Signal<2>,
    wdata: Signal<8>,
    raddr: Signal<2>,
) -> Signal<8> {
    let mem = Mem::<8, 2>::new(clk);
    let rdata = mem.read(raddr);
    mem.write(we, waddr, wdata);
    rdata
}

/// Write every word, read them back, check a write with `we` low changes nothing.
pub fn check() {
    let mut dut = Dut::<Icarus>::open(&memory::circuit()).unwrap();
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
    print!("{}", koel::hdl::verilog::emit(&memory::circuit()));
    check();
    println!("// simulation passed");
}
