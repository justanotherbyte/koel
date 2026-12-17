use koel::prelude::*;

#[koel::module]
fn shift_in(rx: Signal<1>, buffer: Signal<8>) -> Signal<8> {
    cat! { rx, buffer.bits(7, 1) }
}

#[koel::module]
fn mixed<const LO: usize>(a: Signal<4>, b: Signal<8>) -> Signal<9> {
    let joined = cat!(
        a,
        constant::<1, _>(1),
        b.bits(LO + 1, LO),
        b.bits::<2>(1, 0),
    );
    joined
}

#[test]
fn first_part_is_the_high_bits() {
    let c = shift_in::circuit();
    let v = koel::hdl::verilog::emit(&c);
    assert!(v.contains("{rx, "), "{v}");
    let mut dut = Dut::<Icarus>::open(&c).unwrap();
    dut.set("rx", 1);
    dut.set("buffer", 0b0101_0110);
    dut.eval();
    assert_eq!(dut.get("out"), 0b1010_1011);
}

#[test]
fn many_parts_join_in_one_node() {
    let c = mixed::circuit::<4>();
    let concats = c.nodes.iter().filter(|n| n.op == koel::ir::Op::Concat);
    assert_eq!(concats.count(), 1);
    let mut dut = Dut::<Icarus>::open(&c).unwrap();
    dut.set("a", 0b1001);
    dut.set("b", 0b0010_0001);
    dut.eval();
    assert_eq!(dut.get("out"), 0b1_0011_1001);
}

#[test]
#[should_panic(expected = "width mismatch")]
fn wrong_result_width_rejected() {
    Circuit::build("t", || {
        let a: Signal<4> = input("a");
        let _: Signal<9> = cat! { a, a };
    });
}

#[test]
#[should_panic(expected = "koel:")]
fn reversed_slice_rejected() {
    Circuit::build("t", || {
        let a: Signal<4> = input("a");
        let _: Signal<4> = cat! { a, a.bits(0, 3) };
    });
}
