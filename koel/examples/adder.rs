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
    let mut dut = Dut::<Icarus>::open(&adder::circuit()).unwrap();
    for a in 0..16 {
        for b in 0..16 {
            dut.set("a", a);
            dut.set("b", b);
            dut.eval();
            assert_eq!(dut.get("sum"), (a + b) & 0xf, "{a} + {b}");
            assert_eq!(dut.get("carry"), (a + b) >> 4, "{a} + {b}");
        }
    }
}

#[allow(dead_code)]
fn main() {
    print!("{}", koel::hdl::verilog::emit(&adder::circuit()));
    check();
    println!("// simulation passed");
}
