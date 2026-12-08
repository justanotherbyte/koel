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
fn unnamed_tuple(a: Signal<4>) -> (Signal<4>, Signal<4>) {
    (a, !a)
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
    let nested = reg_fb::<2>(&spec, |q| {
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
fn tuple_names_fallback() {
    assert_eq!(port_names(&unnamed_tuple::circuit()), ["a", "out_0", "out_1"]);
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
