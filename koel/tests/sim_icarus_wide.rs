//! Icarus with signals wider than 64 bits.
use koel::prelude::*;

const A: u128 = 0xfedc_ba98_7654_3210_ffff_ffff_ffff_fff0;
const B: u128 = 0x0123_4567_89ab_cdef_0000_0000_0000_0011;
const C: u128 = 0x1_ffff_ffff_ffff_fffe; // 65 bits
const D: u128 = 0xa_bcde_f012_3456_789a_bcde_f012; // 100 bits

fn mask(width: u32) -> u128 {
    if width == 128 {
        u128::MAX
    } else {
        (1 << width) - 1
    }
}

fn bits(v: u128) -> Bits {
    Bits::from(v)
}

/// Ops on 65-, 100- and 128-bit ports and internal nodes.
fn mixed() -> Circuit {
    Circuit::build("mixed", || {
        let a: Signal<128> = input("a");
        let b: Signal<128> = input("b");
        let c: Signal<65> = input("c");
        let d: Signal<100> = input("d");
        let s: Signal<1> = input("s");
        output("sum", (a + b).named("sum_int"));
        output("diff", a - b);
        output("xor", a ^ b);
        output("not", !a);
        output("c2", (c + c).named("c2_int"));
        output("d_not", !d);
        let cd: Signal<165> = c.concat(d);
        output("cd", cd);
        let mid: Signal<64> = a.bits(99, 36);
        output("mid", mid);
        let top: Signal<100> = cd.bits(164, 65);
        output("top", top);
        output("pick", mux(s, a, b));
    })
}

#[test]
fn ops_cross_word_boundaries() {
    let mut dut = Dut::<Icarus>::open(&mixed()).unwrap();
    for (s, sel) in [(0u64, B), (1, A)] {
        dut.set("a", bits(A));
        dut.set("b", bits(B));
        dut.set("c", bits(C));
        dut.set("d", bits(D));
        dut.set("s", s);
        dut.eval();
        assert_eq!(dut.get("sum"), bits(A.wrapping_add(B)));
        assert_eq!(dut.get("sum_int"), bits(A.wrapping_add(B)));
        assert_eq!(dut.get("diff"), bits(A.wrapping_sub(B)));
        assert_eq!(dut.get("xor"), bits(A ^ B));
        assert_eq!(dut.get("not"), bits(!A));
        assert_eq!(dut.get("c2_int"), bits((C + C) & mask(65)));
        assert_eq!(dut.get("d_not"), bits(!D & mask(100)));
        // {c, d}: c sits above bit 100, so build the 165-bit words by hand.
        let lo = D | (C << 100);
        let hi = (C >> 28) as u64;
        assert_eq!(
            dut.get("cd"),
            Bits::from_words(&[lo as u64, (lo >> 64) as u64, hi])
        );
        assert_eq!(dut.get("mid"), bits((A >> 36) & mask(64)));
        assert_eq!(dut.get("top"), bits(((D >> 65) | (C << 35)) & mask(100)));
        assert_eq!(dut.get("pick"), bits(sel));
    }
}

#[test]
fn values_at_the_width_limit() {
    let mut dut = Dut::<Icarus>::open(&mixed()).unwrap();
    dut.set("a", bits(u128::MAX));
    dut.set("b", 1);
    dut.set("c", bits(mask(65)));
    dut.set("d", bits(mask(100)));
    dut.eval();
    assert_eq!(dut.get("sum"), 0);
    assert_eq!(dut.get("not"), 0);
    assert_eq!(dut.get("c2"), bits(mask(65) - 1));
    assert_eq!(dut.get("d_not"), 0);
    assert_eq!(dut.get("a").unwrap().width(), 128);
}

#[test]
#[should_panic(expected = "`c` is 65 bits")]
fn too_wide_set_panics() {
    let mut dut = Dut::<Icarus>::open(&mixed()).unwrap();
    dut.set("c", bits(1 << 65));
}

const K: &str = "8000_0000_0000_0000_0123_4567_89ab_cdef_fedc_ba98_7654_3210_0000_0001_0000_0002\
                 ffff_ffff_ffff_ffff_0000_0000_0000_0000_dead_beef_cafe_f00d_1111_2222_3333_4444";

#[koel::module(outputs(sum, inv, mixed, q))]
fn wide512(
    clk: Clock,
    rst: Reset,
    p: Signal<512>,
    d: Signal<512>,
) -> (Signal<512>, Signal<512>, Signal<512>, Signal<512>) {
    let sum = p + d;
    let inv = !p;
    let mixed = p ^ constant(Bits::from_hex(K));
    let q = reg(&RegSpec::new(clk).reset(rst), d).reset_to(Bits::ones(512));
    (sum, inv, mixed, q)
}

/// 512-bit value with every word distinct.
fn pattern() -> Bits {
    Bits::from_words(
        &(0..8u64)
            .map(|i| (0x0101_0101_0101_0101 * (i + 1)) | (1 << 63))
            .collect::<Vec<_>>(),
    )
}

#[koel::test(wide512)]
fn ops_at_512_bits(dut: &mut Dut<Icarus>) {
    let p = pattern();
    dut.set("p", &p);
    dut.set("d", 1);
    dut.eval();
    // Every word has its top bit set, so adding 1 carries nowhere past word 0.
    let mut sum = p.words().to_vec();
    sum[0] += 1;
    assert_eq!(dut.get("sum"), Bits::from_words(&sum));
    let inv: Vec<u64> = p.words().iter().map(|w| !w).collect();
    assert_eq!(dut.get("inv"), Bits::from_words(&inv));
    let k = Bits::from_hex(K);
    let mixed: Vec<u64> = p
        .words()
        .iter()
        .zip(k.words())
        .map(|(a, b)| a ^ b)
        .collect();
    assert_eq!(dut.get("mixed"), Bits::from_words(&mixed));

    // A carry through all eight words.
    dut.set("p", Bits::ones(512));
    dut.eval();
    assert_eq!(dut.get("sum"), 0);
    assert_eq!(dut.get("inv"), 0);
}

#[koel::test(wide512)]
fn register_at_512_bits(dut: &mut Dut<Icarus>) {
    assert!(matches!(dut.get("q"), Logic::Unknown(_)));
    dut.set("rst", 1);
    dut.step();
    assert_eq!(dut.get("q"), Bits::ones(512));
    dut.set("rst", 0);
    dut.set("d", pattern());
    dut.step();
    assert_eq!(dut.get("q"), pattern());
}
