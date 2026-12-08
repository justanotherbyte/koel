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
    let red = s.eq(constant(RED));
    let green = s.eq(constant(GREEN));
    let yellow = s.eq(constant(YELLOW));
    let next = mux(
        red & go,
        constant(GREEN),
        mux(green, constant(YELLOW), mux(yellow, constant(RED), s)),
    );
    state.assign(next);
    (red, yellow, green)
}

/// Walk red -> green -> yellow -> red.
pub fn check() {
    let c = fsm::circuit();
    let mut sim = Sim::new(&c);
    let light = |sim: &Sim| (sim.get("red"), sim.get("yellow"), sim.get("green"));
    sim.set("rst", 1);
    sim.step();
    sim.set("rst", 0);
    assert_eq!(light(&sim), (1, 0, 0));
    sim.step();
    assert_eq!(light(&sim), (1, 0, 0), "stays red without go");
    sim.set("go", 1);
    sim.step();
    assert_eq!(light(&sim), (0, 0, 1));
    sim.step();
    assert_eq!(light(&sim), (0, 1, 0));
    sim.step();
    assert_eq!(light(&sim), (1, 0, 0));
}

#[allow(dead_code)]
fn main() {
    print!("{}", fsm::circuit().to_verilog());
    check();
    println!("// simulation passed");
}
