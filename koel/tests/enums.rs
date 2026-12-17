//! `#[derive(Enum)]`: widths, and variants used as constants.
use koel::IntoBits;
use koel::prelude::*;

#[derive(Enum)]
enum One {
    Only,
}

#[derive(Enum)]
enum Four {
    _A,
    _B,
    _C,
    _D,
}

#[derive(Enum)]
enum Five {
    _A,
    _B,
    _C,
    _D,
    _E,
}

#[derive(Enum)]
#[repr(u64)]
enum Huge {
    Top = u64::MAX,
}

/// Gaps, and fewer bits than the 7-bit field it is compared with.
#[derive(Debug, Enum)]
enum Opcode {
    Load = 0x03,
    Op = 0x33,
}

#[test]
fn width_holds_the_largest_discriminant() {
    assert_eq!(One::WIDTH, 1);
    assert_eq!(Four::WIDTH, 2);
    assert_eq!(Five::WIDTH, 3);
    assert_eq!(Opcode::WIDTH, 6);
    assert_eq!(Huge::WIDTH, 64);
    assert_eq!(One::Only.into_bits(), Bits::from(0u64));
    assert_eq!(Huge::Top.into_bits(), Bits::from(u64::MAX));
}

#[koel::module]
fn decode(
    clk: Clock,
    rst: Reset,
    op: Signal<7>,
) -> (Signal<1>, Signal<7>, Signal<{ Opcode::WIDTH }>) {
    let load = op == Opcode::Load;
    let swapped = select!(op {
        Opcode::Load => Opcode::Op,
        Opcode::Op => Opcode::Load,
        _ => op,
    });
    let spec = RegSpec::new(clk).reset(rst);
    let next: Signal<{ Opcode::WIDTH }> = mux(load, Opcode::Load, Opcode::Op);
    let last = reg(&spec, next).reset_to(Opcode::Op);
    (load, swapped, last)
}

#[test]
fn variants_are_constants() {
    let mut dut = Dut::<Icarus>::open(&decode::circuit()).unwrap();
    dut.set("rst", 1);
    dut.set("op", Opcode::Load);
    dut.step();
    assert_eq!(dut.get("last"), Opcode::Op, "reset value");
    assert_ne!(dut.get("last"), Opcode::Load);
    assert_eq!(dut.get("load"), 1);
    assert_eq!(dut.get("swapped"), 0x33);
    dut.set("rst", 0);
    dut.step();
    assert_eq!(dut.get("last"), Opcode::Load);
    dut.set("op", Opcode::Op);
    dut.eval();
    assert_eq!(dut.get("load"), 0);
    assert_eq!(dut.get("swapped"), 0x03);
    let unknown = Logic::Unknown("0000x11".into());
    assert!(unknown != Opcode::Load, "x never equals a variant");
    dut.set("op", 0x7f);
    dut.eval();
    assert_eq!(dut.get("swapped"), 0x7f);
}

/// Both branches are variants, so the width comes from the other arm or branch.
#[koel::module]
fn nested(sel: Signal<1>, s: Signal<7>) -> (Signal<7>, Signal<7>) {
    let arm = select!(s {
        Opcode::Load => mux(sel, Opcode::Op, Opcode::Load),
        _ => s,
    });
    let inner = mux(sel, mux(s.bit(0), Opcode::Op, Opcode::Load), s);
    (arm, inner)
}

#[test]
fn mux_of_two_variants_infers_its_width() {
    let mut dut = Dut::<Icarus>::open(&nested::circuit()).unwrap();
    for (sel, s, arm, inner) in [
        (0, 0x03, 0x03, 0x03),
        (1, 0x03, 0x33, 0x33),
        (1, 0x40, 0x40, 0x03),
    ] {
        dut.set("sel", sel);
        dut.set("s", s);
        dut.eval();
        assert_eq!(dut.get("arm"), arm, "sel {sel} s {s:#x}");
        assert_eq!(dut.get("inner"), inner, "sel {sel} s {s:#x}");
    }
}

/// Declared out of numeric order, with gaps.
#[derive(Debug, Enum)]
enum Step {
    A = 5,
    B = 1,
    C = 6,
}

#[koel::module]
fn steps(
    clk: Clock,
    rst: Reset,
    go: Signal<1>,
    raw: Signal<3>,
    wide: Signal<7>,
) -> (Signal<3>, Signal<3>, Signal<1>, Signal<7>) {
    let state = Reg::<{ Step::WIDTH }>::new(&RegSpec::new(clk).reset(rst)).reset_to(Step::A);
    let s = state.q();
    state.assign_fb(|s| mux(go, Step::next(s), s));
    let next = Step::next(raw);
    let only = One::next(go);
    let op = Opcode::next(wide);
    (s, next, only, op)
}

#[test]
fn next_follows_declaration_order() {
    let mut dut = Dut::<Icarus>::open(&steps::circuit()).unwrap();
    dut.set("rst", 1);
    dut.step();
    dut.set("rst", 0);
    dut.set("go", 1);
    for want in [Step::B, Step::C, Step::A, Step::B] {
        dut.step();
        assert_eq!(dut.get("s"), want);
    }
    assert_eq!(dut.get("only"), One::Only as u64);
    dut.set("go", 0);
    dut.step();
    assert_eq!(dut.get("s"), Step::B, "holds without go");
    for raw in 0..8u64 {
        dut.set("raw", raw);
        dut.eval();
        let want = match raw {
            5 => Step::B,
            1 => Step::C,
            _ => Step::A,
        };
        assert_eq!(dut.get("next"), want, "raw {raw}");
    }
    for (wide, want) in [
        (0x03, Opcode::Op),
        (0x33, Opcode::Load),
        (0x43, Opcode::Load),
    ] {
        dut.set("wide", wide);
        dut.eval();
        assert_eq!(dut.get("op"), want, "wide {wide:#x}");
    }
}
