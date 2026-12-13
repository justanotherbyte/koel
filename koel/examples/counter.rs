//! 8-bit counter with enable and synchronous reset.
use koel::prelude::*;

#[koel::module]
pub fn counter(clk: Clock, rst: Reset, en: Signal<1>) -> Signal<8> {
    let spec = RegSpec::new(clk).reset(rst);
    let count = reg_fb(&spec, |q: Signal<8>| q + constant(1)).enable(en);
    count
}

/// Reset, count with enable, hold, wrap at 256.
pub fn check() {
    dut!(dut = counter);
    dut.set("rst", 1);
    dut.step();
    assert_eq!(dut.get("out"), 0);
    dut.set("rst", 0);
    dut.set("en", 1);
    for i in 1..=300u64 {
        dut.step();
        assert_eq!(dut.get("out"), i % 256);
    }
    dut.set("en", 0);
    dut.step();
    assert_eq!(dut.get("out"), 300 % 256);
}

#[allow(dead_code)]
fn main() {
    print!("{}", counter::circuit().to_verilog());
    check();
    println!("// simulation passed");
}
