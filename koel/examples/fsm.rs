//! Traffic light: red until `go`, then green for one cycle, yellow for one, back to red.
use koel::prelude::*;

pub const RED: u64 = 0;
pub const GREEN: u64 = 1;
pub const YELLOW: u64 = 2;

#[koel::module]
pub fn fsm(clk: Clock, rst: Reset, go: Signal<1>) -> (Signal<1>, Signal<1>, Signal<1>) {
    let spec = RegSpec::new(clk).reset(rst);
    let state = Reg::<2>::new(&spec).reset_to(RED);
    let s = state.q();
    let red = s == RED;
    let green = s == GREEN;
    let yellow = s == YELLOW;
    let next = select!(s {
        RED => mux(go, GREEN, s),
        GREEN => YELLOW,
        YELLOW => RED,
        _ => s,
    });
    state.assign(next);
    (red, yellow, green)
}

/// Walk red -> green -> yellow -> red.
pub fn check() {
    let mut dut = Dut::<Icarus>::open(&fsm::circuit()).unwrap();
    let light = |dut: &mut Dut<Icarus>| {
        ["red", "yellow", "green"].map(|n| dut.get(n).to_u64())
    };
    dut.set("rst", 1);
    dut.step();
    dut.set("rst", 0);
    assert_eq!(light(&mut dut), [1, 0, 0]);
    dut.step();
    assert_eq!(light(&mut dut), [1, 0, 0], "stays red without go");
    dut.set("go", 1);
    dut.step();
    assert_eq!(light(&mut dut), [0, 0, 1]);
    dut.step();
    assert_eq!(light(&mut dut), [0, 1, 0]);
    dut.step();
    assert_eq!(light(&mut dut), [1, 0, 0]);
}

#[allow(dead_code)]
fn main() {
    print!("{}", koel::hdl::verilog::emit(&fsm::circuit()));
    check();
    println!("// simulation passed");
}
