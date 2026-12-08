use koel::prelude::*;

#[koel::module]
pub fn adder(a: Signal<4>, b: Signal<4>) -> (Signal<4>, Signal<1>) {
    let wide: Signal<5> = a.zext() + b.zext();
    let sum = wide.bits(3, 0);
    let carry = wide.bit(4);
    (sum, carry)
}

/// Exhaustive simulation against Rust arithmetic.
pub fn check() {
    let c = adder::circuit();
    let mut sim = Sim::new(&c);
    for a in 0..16 {
        for b in 0..16 {
            sim.set("a", a);
            sim.set("b", b);
            sim.eval();
            assert_eq!(sim.get("sum"), (a + b) & 0xf, "{a} + {b}");
            assert_eq!(sim.get("carry"), (a + b) >> 4, "{a} + {b}");
        }
    }
}

#[allow(dead_code)]
fn main() {
    print!("{}", adder::circuit().to_verilog());
    check();
    println!("// simulation passed");
}
