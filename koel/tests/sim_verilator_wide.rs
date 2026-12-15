//! Verilator with signals wider than 64 bits (VlWide in the shim).
use koel::prelude::*;

#[koel::module]
fn arith<const N: usize>(a: Signal<N>, b: Signal<N>) -> Signal<N> {
    output("diff", (a - b).named("diff_w"));
    output("x", a ^ b);
    output("inv", !a);
    a + b
}

fn mask(n: usize) -> u128 {
    if n == 128 {
        u128::MAX
    } else {
        (1u128 << n) - 1
    }
}

/// Values chosen so carries and borrows cross the 32- and 64-bit word boundaries.
fn check_arith<const N: usize>(dut: &mut Dut<Verilator>) {
    let m = mask(N);
    let cases = [
        (u64::MAX as u128, 1),
        (1u128 << 64, 1),
        (m, 1),
        (m, m),
        (
            0x0123_4567_89ab_cdef_fedc_ba98_7654_3210 & m,
            0xffff_ffff_0000_0001_ffff_ffff & m,
        ),
    ];
    for (a, b) in cases {
        dut.set("a", Bits::from(a));
        dut.set("b", Bits::from(b));
        dut.eval();
        assert_eq!(
            dut.get("out"),
            Bits::from(a.wrapping_add(b) & m),
            "{a:#x} + {b:#x}"
        );
        // `a + b` is an unnamed internal node.
        assert_eq!(dut.get("_t2"), Bits::from(a.wrapping_add(b) & m));
        assert_eq!(dut.get("diff"), Bits::from(a.wrapping_sub(b) & m));
        assert_eq!(dut.get("diff_w"), Bits::from(a.wrapping_sub(b) & m));
        assert_eq!(dut.get("x"), Bits::from(a ^ b));
        assert_eq!(dut.get("inv"), Bits::from(!a & m));
        assert_eq!(dut.get("inv").unwrap().width(), N);
    }
}

#[koel::test(arith::<65>)]
fn arith_65(dut: &mut Dut<Verilator>) {
    check_arith::<65>(dut);
}

#[koel::test(arith::<100>)]
fn arith_100(dut: &mut Dut<Verilator>) {
    check_arith::<100>(dut);
}

#[koel::test(arith::<128>)]
fn arith_128(dut: &mut Dut<Verilator>) {
    check_arith::<128>(dut);
}

#[koel::test(arith::<100>)]
fn value_at_width_limit(dut: &mut Dut<Verilator>) {
    dut.set("a", Bits::ones(100));
    dut.set("b", 0);
    dut.eval();
    assert_eq!(dut.get("out"), Bits::ones(100));
    // `!a` must not leak ones above bit 99 into the top VlWide word.
    assert_eq!(dut.get("inv"), 0);
}

#[koel::test(arith::<100>)]
#[should_panic(expected = "needs 101")]
fn too_wide_set_panics(dut: &mut Dut<Verilator>) {
    dut.set("a", Bits::ones(101));
}

fn wiring() -> Circuit {
    Circuit::build("wiring", || {
        let hi: Signal<64> = input("hi");
        let lo: Signal<36> = input("lo");
        let s: Signal<1> = input("s");
        let cat: Signal<100> = hi.concat(lo);
        output("cat", cat);
        output("mid", cat.bits::<41>(80, 40));
        let k: Signal<100> = constant(Bits::from_hex("f_0123_4567_89ab_cdef_0011_2233"));
        output("k", k);
        output("pick", mux(s, cat, k));
    })
}

#[test]
fn concat_select_mux_constant() {
    let mut dut = Dut::<Verilator>::open(&wiring()).unwrap();
    let k: u128 = 0xf_0123_4567_89ab_cdef_0011_2233;
    let (hi, lo) = (0xdead_beef_0bad_f00d_u64, 0xa_bcde_f012_u64);
    dut.set("hi", hi);
    dut.set("lo", lo);
    dut.set("s", 1);
    dut.eval();
    let cat = ((hi as u128) << 36) | lo as u128;
    assert_eq!(dut.get("cat"), Bits::from(cat));
    assert_eq!(dut.get("mid"), Bits::from((cat >> 40) & mask(41)));
    assert_eq!(dut.get("k"), Bits::from(k));
    assert_eq!(dut.get("pick"), Bits::from(cat));
    dut.set("s", 0);
    dut.eval();
    assert_eq!(dut.get("pick"), Bits::from(k));
}

fn wide_reg() -> Circuit {
    Circuit::build("wide_reg", || {
        let spec = RegSpec::new(input("clk")).reset(input("rst"));
        let a: Signal<512> = input("a");
        let b: Signal<512> = input("b");
        output("q", reg(&spec, a + b).reset_to(Bits::ones(512)));
        output("x", a ^ b);
    })
}

#[test]
fn reg_512() {
    let mut dut = Dut::<Verilator>::open(&wide_reg()).unwrap();
    dut.set("rst", 1);
    dut.step();
    assert_eq!(dut.get("q"), Bits::ones(512));

    // ones(256) + 1 carries through four words into bit 256.
    dut.set("rst", 0);
    dut.set("a", Bits::ones(256));
    dut.set("b", 1);
    dut.step();
    let mut words = [0u64; 8];
    words[4] = 1;
    assert_eq!(dut.get("q"), Bits::from_words(&words));

    // ones(512) + 1 wraps to 0; xor flips only bit 0 of all-ones.
    dut.set("a", Bits::ones(512));
    dut.step();
    assert_eq!(dut.get("q"), 0);
    let mut words = [u64::MAX; 8];
    words[0] -= 1;
    assert_eq!(dut.get("x"), Bits::from_words(&words));

    // Distinct words survive the round trip in order.
    let words: Vec<u64> = (0..8u64).map(|i| 0x1111_1111_1111_1111 * (i + 1)).collect();
    dut.set("a", Bits::from_words(&words));
    dut.set("b", 0);
    dut.step();
    assert_eq!(dut.get("q"), Bits::from_words(&words));
    assert_eq!(dut.get("a"), Bits::from_words(&words));
}

#[test]
fn shifts_cross_word_boundaries() {
    let c = Circuit::build("wide_shifts", || {
        let q: Signal<129> = input("q");
        output("left", q << 65);
        output("right", q >> 65);
    });
    let mut dut = Dut::<Verilator>::open(&c).unwrap();
    dut.set("q", Bits::from_words(&[1, 0, 1]));
    dut.eval();
    assert_eq!(dut.get("left"), Bits::from_words(&[0, 2]));
    assert_eq!(dut.get("right"), 1u64 << 63);
}
