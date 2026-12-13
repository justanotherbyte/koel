//! Each op simulated against Rust arithmetic masked to the result width.
use koel::prelude::*;
use proptest::prelude::*;

fn m(w: u32) -> u64 {
    if w == 64 { u64::MAX } else { (1 << w) - 1 }
}

/// Build `out = f(a, b)` over 8-bit inputs and simulate it.
fn run2<const O: usize>(f: fn(Signal<8>, Signal<8>) -> Signal<O>, a: u64, b: u64) -> u64 {
    let c = Circuit::build("t", || output("out", f(input("a"), input("b"))));
    let mut dut = Dut::new(&c);
    dut.set("a", a);
    dut.set("b", b);
    dut.eval();
    dut.get("out")
}

proptest! {
    #[test]
    fn binary_ops(a in 0u64..256, b in 0u64..256) {
        prop_assert_eq!(run2(|a, b| a + b, a, b), (a + b) & 0xff);
        prop_assert_eq!(run2(|a, b| a - b, a, b), a.wrapping_sub(b) & 0xff);
        prop_assert_eq!(run2(|a, b| a & b, a, b), a & b);
        prop_assert_eq!(run2(|a, b| a | b, a, b), a | b);
        prop_assert_eq!(run2(|a, b| a ^ b, a, b), a ^ b);
        prop_assert_eq!(run2(|a, _| !a, a, b), !a & 0xff);
        prop_assert_eq!(run2(|a, b| a.eq(b), a, b), (a == b) as u64);
        prop_assert_eq!(run2(|a, b| a.lt(b), a, b), (a < b) as u64);
        prop_assert_eq!(run2(|a, b| mux(a.bit(0), a, b), a, b), if a & 1 == 1 { a } else { b });
        prop_assert_eq!(run2(|a, b| a.concat::<8, 16>(b), a, b), a << 8 | b);
        prop_assert_eq!(run2(|a, _| a.bits::<5>(6, 2), a, b), (a >> 2) & 0x1f);
        prop_assert_eq!(run2(|a, _| a.bit(7), a, b), a >> 7);
        prop_assert_eq!(run2(|a, _| a.zext::<12>(), a, b), a);
        prop_assert_eq!(run2(|a, _| a.sext::<12>(), a, b), (a as u8 as i8 as i64 as u64) & m(12));
        prop_assert_eq!(run2(|a, _| a.sext::<8>(), a, b), a);
        prop_assert_eq!(run2(|_, _| constant::<8, Sys>(0xa5), a, b), 0xa5);
    }

    #[test]
    fn sixty_four_bit_ops(a: u64, b: u64) {
        let c = Circuit::build("t", || {
            let (x, y): (Signal<64>, Signal<64>) = (input("a"), input("b"));
            output("add", x + y);
            output("sub", x - y);
            output("not", !x);
            output("cat", x.bits::<32>(31, 0).concat::<32, 64>(y.bits::<32>(31, 0)));
            output("sx", x.bits::<32>(31, 0).sext::<64>());
        });
        let mut dut = Dut::new(&c);
        dut.set("a", a);
        dut.set("b", b);
        dut.eval();
        prop_assert_eq!(dut.get("add"), a.wrapping_add(b));
        prop_assert_eq!(dut.get("sub"), a.wrapping_sub(b));
        prop_assert_eq!(dut.get("not"), !a);
        prop_assert_eq!(dut.get("cat"), a << 32 | (b & m(32)));
        prop_assert_eq!(dut.get("sx"), a as u32 as i32 as i64 as u64);
    }
}

#[test]
fn register_enable_and_reset() {
    let c = Circuit::build("t", || {
        let spec = RegSpec::new(input("clk")).reset(input("rst"));
        let d: Signal<4> = input("d");
        output("q", reg(&spec, d).enable(input("en")).reset_to(9));
    });
    let mut dut = Dut::new(&c);
    assert_eq!(dut.get("q"), 9);
    dut.set("d", 3);
    dut.step();
    assert_eq!(dut.get("q"), 9, "enable low holds");
    dut.set("en", 1);
    dut.step();
    assert_eq!(dut.get("q"), 3);
    dut.set("rst", 1);
    dut.step();
    assert_eq!(dut.get("q"), 9, "reset wins over enable");
}
