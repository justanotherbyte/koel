//! A delay line: a Rust loop places one register per pass.
use koel::prelude::*;

#[koel::module]
pub fn pipeline(clk: Clock, d: Signal<8>) -> Signal<8> {
    let spec = RegSpec::new(clk);
    let mut q = d;
    for _ in 0..3 {
        q = reg(&spec, q);
    }
    q
}

/// The trace drawn on the landing page: `out` repeats `d` three clocks later.
pub const TRACE_IN: [u64; 8] = [0x3, 0x7, 0x1, 0x4, 0x0, 0x0, 0x0, 0x0];

pub fn check() {
    // The registers have no reset. Verilator starts them at 0; Icarus would read X.
    let mut dut = Dut::<Verilator>::open(&pipeline::circuit()).unwrap();
    let mut out = Vec::new();
    for d in TRACE_IN {
        dut.set("d", d);
        dut.step();
        out.push(dut.get("out").to_u64());
    }
    // a value driven before edge t appears on out after edge t + 2: three edges, three registers
    assert_eq!(out, [0x0, 0x0, 0x3, 0x7, 0x1, 0x4, 0x0, 0x0]);
}

#[allow(dead_code)]
fn main() {
    print!("{}", koel::hdl::verilog::emit(&pipeline::circuit()));
    check();
    println!("// simulation passed");
}
