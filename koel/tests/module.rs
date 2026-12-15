use koel::ir::Op;
use koel::prelude::*;

fn port_names(c: &Circuit) -> Vec<String> {
    c.nodes
        .iter()
        .filter_map(|n| match &n.op {
            Op::Input(s) | Op::Output(s) => Some(s.clone()),
            _ => None,
        })
        .collect()
}

fn has_name(c: &Circuit, name: &str) -> bool {
    c.nodes.iter().any(|n| n.name.as_deref() == Some(name))
}

#[koel::module]
fn single(a: Signal<4>, b: Signal<4>) -> Signal<4> {
    let x = a ^ b;
    let y: Signal<4> = x.bits(3, 0);
    y
}

#[koel::module]
fn tail_tuple(a: Signal<4>) -> (Signal<4>, Signal<1>) {
    let inv = !a;
    let top = a.bit(3);
    (inv, top)
}

#[koel::module]
fn early_return<const SKIP: bool>(a: Signal<4>) -> (Signal<4>, Signal<4>) {
    let x = !a;
    let y = a;
    if SKIP {
        return (x, y);
    }
    (x, y)
}

#[koel::module]
fn full_adder<D: Domain>(
    a: Signal<1, D>,
    b: Signal<1, D>,
    cin: Signal<1, D>,
) -> (Signal<1, D>, Signal<1, D>) {
    let axb = a ^ b;
    let sum = axb ^ cin;
    let cout = (a & b) | (axb & cin);
    (sum, cout)
}

#[koel::module]
fn widen<const N: usize>(a: Signal<4>) -> Signal<N> {
    a.zext::<N>()
}

#[koel::module(outputs(p, q))]
fn explicit(a: Signal<4>) -> (Signal<4>, Signal<4>) {
    let b = !a;
    (a, b)
}

#[koel::module]
pub fn with_regs(clk: Clock, rst: Reset, d: Signal<2>) -> Signal<2> {
    let spec = RegSpec::new(clk).reset(rst);
    let r = Reg::<2>::new(&spec);
    let q = r.q();
    r.assign(d);
    let nested = reg_fb(&spec, |q: Signal<2>| {
        let next = q + constant(1);
        next
    });
    q ^ nested
}

#[test]
fn single_output_is_out() {
    let c = single::circuit();
    assert_eq!(c.name, "single");
    assert_eq!(port_names(&c), ["a", "b", "out"]);
    assert!(has_name(&c, "x"));
}

#[test]
fn tuple_names_from_tail() {
    let c = tail_tuple::circuit();
    assert_eq!(port_names(&c), ["a", "inv", "top"]);
    assert!(has_name(&c, "inv") && has_name(&c, "top"));
}

#[test]
fn early_return_with_same_names() {
    assert_eq!(
        port_names(&early_return::circuit::<true>()),
        ["a", "x", "y"]
    );
}

#[derive(Domain)]
struct Eth;

#[test]
fn generic_domain_module() {
    let c = full_adder::circuit::<Eth>();
    assert_eq!(port_names(&c), ["a", "b", "cin", "sum", "cout"]);
    assert_eq!(
        koel::hdl::verilog::emit(&c),
        koel::hdl::verilog::emit(&full_adder::circuit::<Sys>())
    );
    let mut d = Dut::<Icarus>::open(&full_adder::circuit::<Sys>()).unwrap();
    for (a, b, cin) in [(1, 1, 1), (1, 0, 0), (0, 1, 1)] {
        d.set("a", a);
        d.set("b", b);
        d.set("cin", cin);
        d.eval();
        let total = a + b + cin;
        assert_eq!(d.get("sum"), total & 1);
        assert_eq!(d.get("cout"), total >> 1);
    }
}

#[test]
fn const_generic_module() {
    let c = widen::circuit::<12>();
    assert!(c.nodes.iter().any(|n| n.op == Op::Zext && n.width == 12));
}

#[test]
fn tuple_names_explicit() {
    assert_eq!(port_names(&explicit::circuit()), ["a", "p", "q"]);
}

#[test]
fn clock_reset_ports_and_nested_lets() {
    let c = with_regs::circuit();
    assert_eq!(port_names(&c), ["clk", "rst", "d", "out"]);
    assert!(has_name(&c, "q") && has_name(&c, "next"));
}

#[test]
fn modules_inline_when_called() {
    let c = Circuit::build("top", || {
        let a = input("a");
        let (inv, _) = tail_tuple(a);
        output("o", single(inv, a));
    });
    assert_eq!(port_names(&c), ["a", "o"]);
}

#[koel::module]
fn delay<D: Domain>(clk: Clock<D>, rst: Reset<D>, d: Signal<1, D>) -> Signal<1, D> {
    let reset: Signal<1, D> = rst;
    reg(&RegSpec::new(clk).reset(reset), d)
}

#[test]
fn signal_and_reset_ports_emit_identical_verilog() {
    let c = Circuit::build("delay", || {
        let clk: Clock = input("clk");
        let rst: Signal = input("rst");
        output("out", delay(clk, rst, input("d")));
    });
    let verilog = koel::hdl::verilog::emit(&c);
    assert_eq!(verilog, koel::hdl::verilog::emit(&delay::circuit::<Eth>()));
    assert!(verilog.contains("always @(posedge clk) begin\n    if (rst)"));
}
