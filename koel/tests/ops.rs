//! Each op simulated against Rust arithmetic masked to the result width.
use koel::prelude::*;
use proptest::prelude::*;

fn m(w: u32) -> u64 {
    if w == 64 { u64::MAX } else { (1 << w) - 1 }
}

/// Every op over 8-bit inputs `a` and `b`, one output each.
fn ops() -> Circuit {
    Circuit::build("ops", || {
        let a: Signal<8> = input("a");
        let b: Signal<8> = input("b");
        output("add", a + b);
        output("sub", a - b);
        output("and", a & b);
        output("or", a | b);
        output("xor", a ^ b);
        output("shl", a << 1);
        output("shr", a >> 1);
        output("not", !a);
        output("eq", a.eq(b));
        output("lt", a.lt(b));
        output("mux", mux(a.bit(0), a, b));
        output("cat", a.concat::<8, 16>(b));
        output("bits", a.bits::<5>(6, 2));
        output("bit", a.bit(7));
        output("zext", a.zext::<12>());
        output("sext", a.sext::<12>());
        output("sext_same", a.sext::<8>());
        output("const", constant::<8, Sys>(0xa5));
        let nib = b.bits::<4>(3, 0);
        output("with_bits_lo", a.with_bits(0, nib));
        output("with_bits_mid", a.with_bits(2, nib));
        output("with_bits_hi", a.with_bits(4, nib));
        output("with_bits_full", a.with_bits(0, b));
        output("with_bit", a.with_bit(7, b.bit(0)));
    })
}

proptest! {
    #[test]
    fn binary_ops(a in 0u64..256, b in 0u64..256) {
        let mut dut = Dut::<Icarus>::open(&ops()).unwrap();
        dut.set("a", a);
        dut.set("b", b);
        dut.eval();
        for (name, expected) in [
            ("add", (a + b) & 0xff),
            ("sub", a.wrapping_sub(b) & 0xff),
            ("and", a & b),
            ("or", a | b),
            ("xor", a ^ b),
            ("shl", (a << 1) & 0xff),
            ("shr", a >> 1),
            ("not", !a & 0xff),
            ("eq", (a == b) as u64),
            ("lt", (a < b) as u64),
            ("mux", if a & 1 == 1 { a } else { b }),
            ("cat", a << 8 | b),
            ("bits", (a >> 2) & 0x1f),
            ("bit", a >> 7),
            ("zext", a),
            ("sext", (a as u8 as i8 as i64 as u64) & m(12)),
            ("sext_same", a),
            ("const", 0xa5),
            ("with_bits_lo", (a & 0xf0) | (b & 0xf)),
            ("with_bits_mid", (a & 0xc3) | (b & 0xf) << 2),
            ("with_bits_hi", (a & 0x0f) | (b & 0xf) << 4),
            ("with_bits_full", b),
            ("with_bit", (a & 0x7f) | (b & 1) << 7),
        ] {
            prop_assert_eq!(dut.get(name), expected, "{}", name);
        }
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
        let mut dut = Dut::<Icarus>::open(&c).unwrap();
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
fn logical_shifts_preserve_width_and_domain_at_boundaries() {
    #[derive(Domain)]
    struct Slow;

    let c = Circuit::build("shifts", || {
        let q: Signal<8, Slow> = input("q");
        let left: Signal<8, Slow> = q << 7;
        let right: Signal<8, Slow> = q >> 7;
        output("left", left);
        output("right", right);
        output("identity", (q << 0) >> 0);
        output("left_width", q << 8);
        output("right_width", q >> 8);
        output("left_large", q << usize::MAX);
        output("right_large", q >> usize::MAX);
        output("single", q.bit(0) >> 1);
    });
    let v = koel::hdl::verilog::emit(&c);
    assert!(v.contains("q << 7"));
    assert!(v.contains("q >> 7"));

    let mut dut = Dut::<Icarus>::open(&c).unwrap();
    dut.set("q", 0x83);
    dut.eval();
    assert_eq!(dut.get("left"), 0x80);
    assert_eq!(dut.get("right"), 1);
    assert_eq!(dut.get("identity"), 0x83);
    for name in [
        "left_width",
        "right_width",
        "left_large",
        "right_large",
        "single",
    ] {
        assert_eq!(dut.get(name), 0, "{name}");
    }
}

/// Signal indexes that are too narrow, exact and too wide, for several widths of `x`.
fn bit_selects() -> Circuit {
    Circuit::build("bit_selects", || {
        let x: Signal<8> = input("x");
        let i = input::<4, Sys, _>("i");
        output("narrow", x.bit(i.bits::<2>(1, 0)));
        output("exact", x.bit(i.bits::<3>(2, 0)));
        output("over", x.bit(i));
        output("five", x.bits::<5>(4, 0).bit(i.bits::<3>(2, 0)));
        output("one", x.bit(0).bit(i.bit(0)));
        output("one_over", x.bit(0).bit(i));
    })
}

fn check_bit_selects<S: koel::sim::Simulator>() {
    let mut dut = Dut::<S>::open(&bit_selects()).unwrap();
    for x in 0..256u64 {
        dut.set("x", x);
        for i in 0..16 {
            dut.set("i", i);
            dut.eval();
            for (name, expected) in [
                ("narrow", x >> (i & 3)),
                ("exact", x >> (i & 7)),
                ("over", x >> i),
                ("five", (x & 0x1f) >> (i & 7)),
                ("one", (x & 1) >> (i & 1)),
                ("one_over", (x & 1) >> i),
            ] {
                assert_eq!(dut.get(name), expected & 1, "{name}: x={x:#x} i={i}");
            }
        }
    }
}

#[test]
fn bit_by_signal_on_icarus() {
    check_bit_selects::<Icarus>();
}

#[test]
fn bit_by_signal_on_verilator() {
    check_bit_selects::<Verilator>();
}

#[test]
fn bit_by_signal_guards_only_indexes_that_can_overflow() {
    let c = Circuit::build("t", || {
        let x: Signal<8> = input("x");
        let five: Signal<5> = input("five");
        let i: Signal<3> = input("i");
        output("constant", x.bit(3));
        output("exact", x.bit(i));
        output("narrow", x.bit(input::<2, _, _>("n")));
        output("over", x.bit(input::<4, _, _>("o")));
        output("uneven", five.bit(i));
    });
    let v = koel::hdl::verilog::emit(&c);
    for needle in [
        "= x[3:3];",
        "= x[i];",
        "= x[{1'd0, n}];",
        "= o < 4'd8 ? x[o[2:0]] : 1'd0;",
        "= i < 3'd5 ? five[i] : 1'd0;",
    ] {
        assert!(v.contains(needle), "missing `{needle}` in\n{v}");
    }
}

#[test]
fn one_bit_signals_are_scalars() {
    use koel::hdl::{HDLTransformer, SystemVerilog, Verilog};

    let c = Circuit::build("t", || {
        let spec = RegSpec::new(input("clk"));
        let a: Signal<1> = input("a");
        let i: Signal<2> = input("i");
        output("constant", a.bit(0));
        output("dynamic", a.bit(i));
        output("extended", a.sext::<4>());
        output("q", reg(&spec, a).named("state"));
        let mem = Mem::<1, 2>::new(input("clk2"));
        output("read", mem.read(i));
        mem.write(a, i, a);
    });
    let v = Verilog.transform(&c);
    let sv = SystemVerilog.transform(&c);
    for (source, needles) in [
        (
            &v,
            [
                "input wire a,",
                "output wire q,",
                "reg state;",
                "reg _t3 [0:3];",
            ],
        ),
        (
            &sv,
            [
                "input logic a,",
                "output logic q,",
                "logic state;",
                "logic _t3 [0:3];",
            ],
        ),
    ] {
        for needle in needles {
            assert!(source.contains(needle), "missing `{needle}` in\n{source}");
        }
        assert!(!source.contains("[0:0]"), "{source}");
    }

    // Indexing a scalar is illegal, so this also checks that the selects compile.
    let mut dut = Dut::<Icarus>::open(&c).unwrap();
    for a in 0..2 {
        dut.set("a", a);
        for i in 0..4 {
            dut.set("i", i);
            dut.eval();
            assert_eq!(dut.get("constant"), a);
            assert_eq!(dut.get("dynamic"), if i == 0 { a } else { 0 });
            assert_eq!(dut.get("extended"), a * 0xf);
        }
    }
}

#[test]
#[should_panic(expected = "width mismatch in #1 (Select { hi: 8, lo: 8 })")]
fn constant_bit_out_of_range_fails_elaboration() {
    Circuit::build("t", || {
        let x: Signal<8> = input("x");
        output("out", x.bit(8));
    });
}

#[test]
fn register_enable_and_reset() {
    let c = Circuit::build("t", || {
        let spec = RegSpec::new(input("clk")).reset(input("rst"));
        let d: Signal<4> = input("d");
        output("q", reg(&spec, d).enable(input("en")).reset_to(9));
    });
    let mut dut = Dut::<Icarus>::open(&c).unwrap();
    dut.set("rst", 1);
    dut.step();
    assert_eq!(dut.get("q"), 9);
    dut.set("rst", 0);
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

#[test]
fn integer_constants_infer_width_and_domain() {
    #[derive(Domain)]
    struct Slow;

    let c = Circuit::build("t", || {
        let a: Signal<8, Slow> = 40u16.try_into().unwrap();
        output("sum", a + 2);
        output("equal", a.eq(40usize));
        output("max", Signal::<64>::try_from(u64::MAX).unwrap());
    });
    let mut dut = Dut::<Icarus>::open(&c).unwrap();
    dut.eval();
    assert_eq!(dut.get("sum"), 42);
    assert_eq!(dut.get("equal"), 1);
    assert_eq!(dut.get("max"), u64::MAX);
}

#[test]
fn invalid_constants_return_errors_without_adding_nodes() {
    use koel::ConstantError;
    assert_eq!(
        Signal::<8>::try_from(1).unwrap_err(),
        ConstantError::OutsideElaboration
    );
    let c = Circuit::build("t", || {
        assert_eq!(
            Signal::<0>::try_from(0).unwrap_err(),
            ConstantError::InvalidWidth(0)
        );
        assert!(Signal::<4>::try_from(16).is_err());
        assert!(Signal::<64>::try_from(-1).is_err());
        assert!(Signal::<64>::try_from(1u128 << 64).is_err());
    });
    assert!(c.nodes.is_empty());
}

#[test]
#[should_panic(expected = "constant 16 does not fit in 4 unsigned bits")]
fn invalid_literal_fails_elaboration() {
    Circuit::build("t", || {
        let a: Signal<4> = input("a");
        output("out", a + 16);
    });
}

#[test]
#[should_panic(expected = "with_bits: bits 8..=5 do not fit in 8 bits")]
fn with_bits_out_of_range_fails_elaboration() {
    Circuit::build("t", || {
        let a: Signal<8> = input("a");
        let nib: Signal<4> = input("nib");
        output("out", a.with_bits(5, nib));
    });
}

/// `B: Bundle<D>` alone must be enough to call `mux`.
fn pick<D: Domain, B: Bundle<D>>(sel: Signal<1, D>, a: B, b: B) -> B {
    mux(sel, a, b)
}

#[test]
fn mux_is_generic_over_bundles() {
    #[derive(Bundle)]
    struct Tagged<const W: usize, T>
    where
        T: Copy,
    {
        data: Signal<W>,
        tag: T,
    }
    let c = Circuit::build("generic_mux", || {
        let (sel, a, b) = (input("sel"), input::<8, _, _>("a"), input("b"));
        let t = pick(sel, Tagged { data: a, tag: b }, Tagged { data: b, tag: a });
        output("data", t.data);
        output("tag", t.tag);
    });
    let mut dut = Dut::<Icarus>::open(&c).unwrap();
    dut.set("a", 3);
    dut.set("b", 5);
    for (sel, data, tag) in [(1, 3, 5), (0, 5, 3)] {
        dut.set("sel", sel);
        dut.eval();
        assert_eq!(dut.get("data"), data);
        assert_eq!(dut.get("tag"), tag);
    }
}

#[test]
fn mux_infers_signal_branches_and_preserves_bundles() {
    #[derive(Bundle)]
    struct Pair {
        x: Signal<8>,
        y: Signal<8>,
    }

    let c = Circuit::build("t", || {
        let sel: Signal<1> = input("sel");
        let a: Signal<8> = input("a");
        let x = mux(sel, 1u8, a);
        let y = mux(sel, a, 2usize);
        let z: Signal<8> = mux(sel, 3, 4);
        let pair = mux(sel, Pair { x, y }, Pair { x: y, y: x });
        output("x", pair.x);
        output("y", pair.y);
        output("z", z);
        output("nested", mux(sel, 0, mux(a.lt(10), a + 1, a & 7)));
    });
    let mut dut = Dut::<Icarus>::open(&c).unwrap();
    dut.set("a", 8);
    for (sel, expected) in [(0, [2, 8, 4, 9]), (1, [1, 8, 3, 0])] {
        dut.set("sel", sel);
        dut.eval();
        assert_eq!(
            ["x", "y", "z", "nested"].map(|n| dut.get(n).to_u64()),
            expected
        );
    }
}

#[test]
fn input_infers_width_and_domain_from_operands() {
    #[derive(Domain)]
    struct Slow;

    let c = Circuit::build("t", || {
        let a: Signal<8, Slow> = input("a");
        let sel = input("sel");
        let b = input("b");
        output("sum", a + input("rhs"));
        output("diff", a - b);
        output("equal", a.eq(input("eq")));
        output("less", a.lt(input("lt")));
        output("left", mux(sel, input("x"), a));
        output("right", mux(sel, a, input("y")));
    });
    let mut dut = Dut::<Icarus>::open(&c).unwrap();
    for (name, value) in [
        ("a", 250),
        ("rhs", 8),
        ("b", 10),
        ("eq", 250),
        ("lt", 251),
        ("x", 42),
        ("y", 99),
    ] {
        dut.set(name, value);
    }
    for (sel, left, right) in [(0, 250, 99), (1, 42, 250)] {
        dut.set("sel", sel);
        dut.eval();
        assert_eq!(dut.get("sum"), 2);
        assert_eq!(dut.get("diff"), 240);
        assert_eq!(dut.get("equal"), 1);
        assert_eq!(dut.get("less"), 1);
        assert_eq!(dut.get("left"), left);
        assert_eq!(dut.get("right"), right);
    }
}
