use koel::hdl::verilog;
use koel::prelude::*;
use koel_vivado::{Drive, Lvcmos33, Pin, PullUp};

#[derive(Interface)]
struct Uart {
    tx: Signal<1>,
}

#[derive(Interface)]
struct Outs<const N: usize> {
    led: Signal<N>,
    uart: Uart,
}

#[koel::module]
fn blink<const N: usize>(clk: Clock, rst: Reset) -> Outs<N> {
    let spec = RegSpec::new(clk).reset(rst);
    let led = reg_fb(&spec, |q: Signal<N>| q + 1);
    let uart = Uart { tx: led.bit(0) };
    Outs { led, uart }
}

type Io<const L: u128> = Pin<L, Lvcmos33>;

#[koel::pins]
struct UartPins {
    tx: Io<"D10">,
}

#[koel::pins(blink::<4>)]
struct Board {
    clk: Pin<"E3", Lvcmos33>,
    rst: Pin<"D9", Lvcmos33, PullUp>,
    led: (
        Io<"H5">,
        Io<"J5">,
        Io<"T9">,
        Pin<"T10", Lvcmos33, (Drive<8>, PullUp)>,
    ),
    uart: UartPins,
}

#[test]
fn constraints() {
    insta::assert_snapshot!(koel_vivado::emit::<Board>());
}

#[test]
fn circuit_uses_the_checked_generics() {
    assert_eq!(
        verilog::emit(&Board::circuit()),
        verilog::emit(&blink::circuit::<4>())
    );
    assert_eq!(Board::modules(), blink::modules::<4>());
}

mod names {
    use super::*;

    #[derive(Interface)]
    struct Pair(Signal<1>, Signal<2>);

    #[derive(Interface)]
    struct Bus<D: 'static = Sys> {
        r#type: Signal<2, D>,
        rx: Signal<1, Async>,
    }

    #[koel::module]
    fn unnamed(bus: Bus, pair: Pair) -> Pair {
        let _ = (bus.rx, pair.0);
        Pair(pair.1.bit(0), bus.r#type)
    }

    #[koel::module]
    fn single(clk: Clock, d: Signal<1>) -> Signal<1> {
        reg(&RegSpec::new(clk), d)
    }

    #[koel::module(outputs(lo, hi))]
    fn split<D: Domain>(x: Signal<2, D>) -> (Signal<1, D>, Signal<1, D>) {
        (x.bit(0), x.bit(1))
    }

    #[koel::pins]
    struct BusPins {
        r#type: (Io<"A1">, Io<"A2">),
        rx: (Io<"A3">,),
    }

    #[koel::pins(unnamed)]
    struct Unnamed {
        bus: BusPins,
        pair_0: Io<"A4">,
        pair_1: (Io<"A5">, Io<"A6">),
        out_0: Io<"A7">,
        out_1: (Io<"A8">, Io<"A9">),
    }

    #[koel::pins(single)]
    struct Single {
        clk: Io<"A1">,
        d: Io<"A2">,
        out: Io<"A3">,
    }

    #[koel::pins(split::<Sys>)]
    struct Split {
        x: (Io<"A1">, Io<"A2">),
        lo: Io<"A3">,
        hi: Io<"A4">,
    }

    /// The compile-time names must be the ones elaboration gives the ports.
    fn assert_same_ports<P: koel::pins::PinMap>(circuit: Circuit) {
        let mut ports = Vec::new();
        for node in &circuit.nodes {
            if let koel::ir::Op::Input(name) | koel::ir::Op::Output(name) = &node.op {
                match node.width {
                    1 => ports.push(name.clone()),
                    w => ports.extend((0..w).map(|i| format!("{name}[{i}]"))),
                }
            }
        }
        let mut pins: Vec<_> = koel::pins::pads::<P>().into_iter().map(|p| p.0).collect();
        ports.sort();
        pins.sort();
        assert_eq!(pins, ports);
    }

    #[test]
    fn match_the_elaborated_ports() {
        assert_same_ports::<Board>(Board::circuit());
        assert_same_ports::<Unnamed>(Unnamed::circuit());
        assert_same_ports::<Single>(Single::circuit());
        assert_same_ports::<Split>(Split::circuit());
    }
}

#[koel::module]
fn pad(low: Signal<1>, sda: Inout<1, Async>) {
    sda.drive(low, 0);
}

#[koel::pins(pad)]
struct PadBoard {
    low: Io<"A1">,
    sda: Pin<"C4", Lvcmos33, PullUp>,
}

#[test]
fn inout_port_takes_a_pin() {
    assert!(koel_vivado::emit::<PadBoard>().contains("PACKAGE_PIN C4"));
}

#[koel::module]
fn gate(a: Signal<1>) -> Signal<1> {
    let en: Signal<1> = input("en");
    a & en
}

/// The port that `gate` declares in its body becomes a port of this module too.
#[koel::module]
fn outer(a: Signal<1>) -> Signal<1> {
    gate(a)
}

#[koel::pins(outer)]
struct OuterBoard {
    a: Io<"D9">,
    out: Io<"H5">,
}

#[test]
#[should_panic(expected = "koel: port `en` has no pin because the body of `outer`")]
fn circuit_rejects_a_port_declared_in_the_body() {
    OuterBoard::circuit();
}

#[test]
#[should_panic(expected = "koel: port `en` has no pin because the body of `outer`")]
fn modules_rejects_a_port_declared_in_the_body() {
    OuterBoard::modules();
}
