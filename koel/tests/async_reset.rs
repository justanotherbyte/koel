//! `RegSpec::async_reset` and `sync_release`.
use koel::hdl::verilog;
use koel::prelude::*;

#[koel::module]
fn regs(clk: Clock, rst: Reset, en: Signal<1>, d: Signal<8>) -> (Signal<8>, Signal<8>, Signal<8>) {
    let spec = RegSpec::new(clk).async_reset(rst);
    let a = reg(&spec, d).enable(en).reset_to(3);
    let b = reg(&spec, a);
    let c = reg(&RegSpec::new(clk).reset(rst), d);
    (a, b, c)
}

#[test]
fn async_registers_share_one_if() {
    insta::assert_snapshot!(verilog::emit(&regs::circuit()));
}

/// Registers reset by an active-low pin through `sync_release`.
#[koel::module]
fn pin(clk: Clock, rst_n: Signal<1, Async>, d: Signal<8>) -> Signal<8> {
    let rst = sync_release(clk, !rst_n);
    reg(&RegSpec::new(clk).async_reset(rst), d).reset_to(7)
}

fn resets_without_a_clock<S: koel::sim::Simulator>(dut: &mut Dut<S>) {
    dut.set("clk", 0);
    dut.set("d", 9);
    dut.set("rst_n", 0);
    dut.eval();
    assert_eq!(dut.get("out"), 7, "low from the start");

    dut.set("rst_n", 1);
    dut.eval();
    for want in [7, 7, 9] {
        dut.step();
        assert_eq!(dut.get("out"), want, "released on the second edge");
    }

    dut.set("rst_n", 0);
    dut.eval();
    assert_eq!(dut.get("out"), 7, "no edge needed");
}

#[koel::test(pin)]
fn resets_without_a_clock_on_icarus(dut: &mut Dut<Icarus>) {
    resets_without_a_clock(dut);
}

#[koel::test(pin)]
fn resets_without_a_clock_on_verilator(dut: &mut Dut<Verilator>) {
    resets_without_a_clock(dut);
}

/// One register reset by whatever `source` makes of two inputs.
fn reset_by(source: impl FnOnce(RegSpec, Signal, Signal) -> Signal) {
    Circuit::build("t", || {
        let clk: Clock = input("clk");
        let rst = source(RegSpec::new(clk), input("a"), input("b"));
        let spec = RegSpec::new(clk).async_reset(rst);
        output("q", reg(&spec, constant::<1, Sys>(1)));
    });
}

#[test]
fn glitch_free_resets_accepted() {
    reset_by(|_, a, _| !a);
    reset_by(|spec, a, b| reg(&spec, a | b));
    reset_by(|spec, a, _| reg(&spec, a.zext::<2>()).bit(1));
    reset_by(|_, a, _| {
        let w = Wire::new();
        let q = w.q();
        w.assign(a);
        q
    });
}

#[test]
#[should_panic(expected = "comes from logic")]
fn reset_from_logic_rejected() {
    reset_by(|_, a, b| !(a | b));
}

#[test]
#[should_panic(expected = "combinational loop")]
fn register_resetting_itself_rejected() {
    Circuit::build("t", || {
        let rst = Wire::<1>::new();
        let q = reg(
            &RegSpec::new(input("clk")).async_reset(rst.q()),
            constant(1),
        );
        rst.assign(q);
        output("q", q);
    });
}

#[test]
#[should_panic(expected = "either `reset` or `async_reset`")]
fn async_after_sync_rejected() {
    reset_by(|spec, a, b| reg(&spec.reset(a).async_reset(b), a));
}

#[test]
#[should_panic(expected = "either `reset` or `async_reset`")]
fn sync_after_async_rejected() {
    reset_by(|spec, a, b| reg(&spec.async_reset(a).reset(b), a));
}

#[koel::module]
fn either(a: Signal<1>, b: Signal<1>) -> Signal<1> {
    a | b
}

#[koel::module]
fn held(clk: Clock, rst: Reset) -> Signal<1> {
    reg(&RegSpec::new(clk).async_reset(rst), constant(1))
}

#[koel::module]
fn split_logic(clk: Clock, a: Signal<1>, b: Signal<1>) -> Signal<1> {
    held(clk, either(a, b))
}

#[test]
#[should_panic(expected = "comes from logic")]
fn reset_from_logic_in_another_module_rejected() {
    split_logic::modules();
}
