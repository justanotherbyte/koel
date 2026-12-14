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

#[koel::module]
fn half_adder(a: Signal<1>, b: Signal<1>) -> (Signal<1>, Signal<1>) {
    let sum = a ^ b;
    let carry = a & b;
    (sum, carry)
}

#[koel::module]
fn full_adder(a: Signal<1>, b: Signal<1>, cin: Signal<1>) -> (Signal<1>, Signal<1>) {
    let (s1, c1) = half_adder(a, b);
    let (sum, c2) = half_adder(s1, cin);
    let carry = c1 | c2;
    (sum, carry)
}

/// Ripple carry adder built bit by bit with `Signal::from_bits`.
#[koel::module]
pub fn rca(a: Signal<4>, b: Signal<4>, cin: Signal<1>) -> (Signal<4>, Signal<1>) {
    let mut carry = cin;
    let sum = Signal::from_bits(std::array::from_fn(|i| {
        let (s, c) = full_adder(a.bit(i), b.bit(i), carry);
        carry = c;
        s
    }));
    (sum, carry)
}

/// All 512 inputs against `a + b + cin`.
pub fn check_rca() {
    let mut dut = Dut::<Icarus>::open(&rca::circuit()).unwrap();
    for a in 0..16 {
        for b in 0..16 {
            for cin in 0..2 {
                dut.set("a", a);
                dut.set("b", b);
                dut.set("cin", cin);
                dut.eval();
                let want = a + b + cin;
                assert_eq!(dut.get("sum"), want & 0xf, "{a} + {b} + {cin}");
                assert_eq!(dut.get("carry"), want >> 4, "{a} + {b} + {cin}");
            }
        }
    }
}

#[allow(dead_code)]
fn main() {
    print!("{}", koel::hdl::verilog::emit(&adder::circuit()));
    check();
    check_rca();
    println!("// simulation passed");
}
