//! 8-bit counter with enable and synchronous reset.
use koel::prelude::*;

#[koel::module]
pub fn counter(clk: Clock, rst: Reset, en: Signal<1>) -> Signal<8> {
    let spec = RegSpec::new(clk).reset(rst);
    let count = reg_fb::<8>(&spec, |q| q + constant(1)).enable(en);
    count
}

/// Reset, count with enable, hold, wrap at 256.
pub fn check() {
    let c = counter::circuit();
    let mut sim = Sim::new(&c);
    sim.set("rst", 1);
    sim.step();
    assert_eq!(sim.get("out"), 0);
    sim.set("rst", 0);
    sim.set("en", 1);
    for i in 1..=300u64 {
        sim.step();
        assert_eq!(sim.get("out"), i % 256);
    }
    sim.set("en", 0);
    sim.step();
    assert_eq!(sim.get("out"), 300 % 256);
}

#[allow(dead_code)]
fn main() {
    print!("{}", counter::circuit().to_verilog());
    check();
    println!("// simulation passed");
}
