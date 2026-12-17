//! Traffic light: red until `go`, then green for one cycle, yellow for one, back to red.
use koel::prelude::*;

#[derive(Enum)]
enum Light {
    Red,
    Green,
    Yellow,
}

#[koel::module]
pub fn fsm(clk: Clock, rst: Reset, go: Signal<1>) -> (Signal<1>, Signal<1>, Signal<1>) {
    let spec = RegSpec::new(clk).reset(rst);
    let state = Reg::<{ Light::WIDTH }>::new(&spec).reset_to(Light::Red);
    let s = state.q();
    let red = s == Light::Red;
    let green = s == Light::Green;
    let yellow = s == Light::Yellow;
    let next = select!(s {
        Light::Red => mux(go, Light::Green, s),
        Light::Green => Light::Yellow,
        Light::Yellow => Light::Red,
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
