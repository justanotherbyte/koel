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

#[derive(Interface)]
struct Pins<D = Sys> {
    lo: Signal<1, D>,
    hi: Signal<1, D>,
}

#[derive(Interface)]
struct Bus<D = Sys> {
    pins: Pins<D>,
    r#type: Signal<2, D>,
}

#[koel::module]
fn struct_out(a: Signal<2>) -> Bus {
    Bus {
        pins: Pins {
            lo: a.bit(0),
            hi: a.bit(1),
        },
        r#type: !a,
    }
}

#[test]
fn struct_fields_become_ports() {
    let c = struct_out::circuit();
    assert_eq!(port_names(&c), ["a", "pins_lo", "pins_hi", "type"]);
    let mut d = Dut::<Icarus>::open(&c).unwrap();
    d.set("a", 0b10);
    d.eval();
    assert_eq!(d.get("pins_lo"), 0);
    assert_eq!(d.get("pins_hi"), 1);
    assert_eq!(d.get("type"), 0b01);
}

#[koel::module]
fn struct_in_tuple(a: Signal<2>) -> (Pins, Signal<2>) {
    let tx = Pins {
        lo: a.bit(0),
        hi: a.bit(1),
    };
    let echo = a;
    (tx, echo)
}

#[koel::module(outputs(rx))]
fn struct_named(a: Signal<2>) -> Pins {
    Pins {
        lo: a.bit(0),
        hi: a.bit(1),
    }
}

#[test]
fn struct_ports_take_the_tuple_or_explicit_name_as_prefix() {
    assert_eq!(
        port_names(&struct_in_tuple::circuit()),
        ["a", "tx_lo", "tx_hi", "echo"]
    );
    assert_eq!(
        port_names(&struct_named::circuit()),
        ["a", "rx_lo", "rx_hi"]
    );
}

#[koel::module]
fn struct_generic<D: Domain>(a: Signal<2, D>) -> Pins<D> {
    Pins {
        lo: a.bit(0),
        hi: a.bit(1),
    }
}

/// Fields in different domains.
#[derive(Interface)]
struct Mixed {
    fast: Signal<1, Eth>,
    slow: Signal<1>,
    pin: Signal<1, Async>,
}

#[koel::module]
fn struct_mixed(f: Signal<1, Eth>, s: Signal<1>, p: Signal<1, Async>) -> Mixed {
    Mixed {
        fast: f,
        slow: s,
        pin: p,
    }
}

#[derive(Interface)]
struct Pair(Signal<1>, Signal<1>);

#[koel::module]
fn struct_tuple(a: Signal<1>) -> Pair {
    Pair(a, !a)
}

#[test]
fn struct_domains_and_tuple_structs() {
    assert_eq!(
        port_names(&struct_generic::circuit::<Eth>()),
        ["a", "lo", "hi"]
    );
    assert_eq!(
        port_names(&struct_mixed::circuit()),
        ["f", "s", "p", "fast", "slow", "pin"]
    );
    assert_eq!(
        port_names(&struct_tuple::circuit()),
        ["a", "out_0", "out_1"]
    );
}

#[test]
#[should_panic(expected = "duplicate port name `lo`")]
fn struct_port_clash_rejected() {
    Circuit::build("t", || {
        let lo: Signal<1> = input("lo");
        koel::Interface::output_ports(Pins { lo, hi: lo }, None);
    });
}

/// One value in one domain for `reg`, and separate ports at the boundary.
#[derive(Bundle, Interface)]
struct Both<D = Sys> {
    x: Signal<1, D>,
    y: Signal<1, D>,
}

#[koel::module]
fn struct_both(clk: Clock, a: Signal<1>) -> Both {
    reg(&RegSpec::new(clk), Both { x: a, y: !a })
}

#[test]
fn struct_can_be_bundle_and_interface() {
    assert_eq!(port_names(&struct_both::circuit()), ["clk", "a", "x", "y"]);
}

#[koel::module]
fn struct_in(bus: Bus, k: Signal<1>) -> Pins {
    Pins {
        lo: bus.pins.lo ^ k,
        hi: bus.pins.hi & bus.r#type.bit(0),
    }
}

#[test]
fn interface_params_become_input_ports() {
    let c = struct_in::circuit();
    assert_eq!(
        port_names(&c),
        ["bus_pins_lo", "bus_pins_hi", "bus_type", "k", "lo", "hi"]
    );
    let mut d = Dut::<Icarus>::open(&c).unwrap();
    d.set("bus_pins_lo", 1);
    d.set("bus_pins_hi", 1);
    d.set("bus_type", 0b01);
    d.set("k", 1);
    d.eval();
    assert_eq!(d.get("lo"), 0);
    assert_eq!(d.get("hi"), 1);
}

/// An input-only interface: a `Clock` field can be an input but not an output.
#[derive(Interface)]
struct ClkIn {
    clk: Clock,
    d: Signal<1>,
    pin: Signal<1, Async>,
}

#[koel::module]
fn struct_clk_in(sys: ClkIn) -> (Signal<1>, Signal<1, Async>) {
    let q = reg(&RegSpec::new(sys.clk), sys.d);
    let pin = sys.pin;
    (q, pin)
}

#[test]
fn interface_input_can_hold_clock_and_async() {
    assert_eq!(
        port_names(&struct_clk_in::circuit()),
        ["sys_clk", "sys_d", "sys_pin", "q", "pin"]
    );
}

#[koel::module]
fn pair_in(p: Pair) -> Signal<1> {
    p.0 ^ p.1
}

#[test]
fn tuple_struct_params_use_index_names() {
    assert_eq!(port_names(&pair_in::circuit()), ["p_0", "p_1", "out"]);
}
