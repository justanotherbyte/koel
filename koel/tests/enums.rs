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
