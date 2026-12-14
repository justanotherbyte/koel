//! 2 × 2 systolic array for matrix multiply. Rows of A enter from the left,
//! columns of B from the top, skewed by one cycle per row and column.
//! Each cell multiplies, accumulates, and passes its operands on.
use koel::prelude::*;

/// a × b by shift and add. A plain Rust loop, unrolled while the circuit is built.
fn mul(a: Signal<4>, b: Signal<4>) -> Signal<16> {
    let mut shifted = a.zext::<16>();
    let mut sum: Signal<16> = constant(0);
    for i in 0..4 {
        sum = sum + mux(b.bit(i), shifted, 0);
        shifted = shifted + shifted;
    }
    sum
}

/// One processing element: an accumulator fed by the product of its operands.
fn pe(spec: &RegSpec, a: Signal<4>, b: Signal<4>) -> Signal<16> {
    reg_fb(spec, |acc: Signal<16>| acc + mul(a, b))
}

#[koel::module]
pub fn systolic(
    clk: Clock,
    rst: Reset,
    a0: Signal<4>,
    a1: Signal<4>,
    b0: Signal<4>,
    b1: Signal<4>,
) -> (Signal<16>, Signal<16>, Signal<16>, Signal<16>) {
    let spec = RegSpec::new(clk).reset(rst);
    // operands move one cell right (a) or down (b) per clock
    let a0_d = reg(&spec, a0);
    let a1_d = reg(&spec, a1);
    let b0_d = reg(&spec, b0);
    let b1_d = reg(&spec, b1);
    let c00 = pe(&spec, a0, b0);
    let c01 = pe(&spec, a0_d, b1);
    let c10 = pe(&spec, a1, b0_d);
    let c11 = pe(&spec, a1_d, b1_d);
    (c00, c01, c10, c11)
}

/// [[1, 2], [3, 4]] × [[5, 6], [7, 8]] = [[19, 22], [43, 50]].
pub fn check() {
    let a = [[1, 2], [3, 4]];
    let b = [[5, 6], [7, 8]];
    let mut dut = Dut::<Icarus>::open(&systolic::circuit()).unwrap();
    dut.set("rst", 1);
    dut.step();
    dut.set("rst", 0);
    // row i of A and column j of B start i and j cycles late
    let at = |i: usize, t: usize| t.checked_sub(i).filter(|k| *k < 2).map_or(0, |k| a[i][k]);
    let bt = |j: usize, t: usize| t.checked_sub(j).filter(|k| *k < 2).map_or(0, |k| b[k][j]);
    for t in 0..4 {
        dut.set("a0", at(0, t));
        dut.set("a1", at(1, t));
        dut.set("b0", bt(0, t));
        dut.set("b1", bt(1, t));
        dut.step();
    }
    let c = ["c00", "c01", "c10", "c11"].map(|n| dut.get(n).to_u64());
    assert_eq!(c, [19, 22, 43, 50]);
}

#[allow(dead_code)]
fn main() {
    print!("{}", koel::hdl::verilog::emit(&systolic::circuit()));
    check();
    println!("// simulation passed");
}
