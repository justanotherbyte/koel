use koel::hdl::verilog;
use koel::prelude::*;
use koel_quartus::{Drive, Lvttl33, Pin, PullUp};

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

type Io<const L: u128> = Pin<L, Lvttl33>;

#[koel::pins]
struct UartPins {
    tx: Io<"PIN_V10">,
}

#[koel::pins(blink::<4>)]
struct Board {
    clk: Pin<"PIN_P11", Lvttl33>,
    rst: Pin<"PIN_C10", Lvttl33, PullUp>,
    led: (
        Io<"PIN_A8">,
        Io<"PIN_A9">,
        Io<"PIN_A10">,
        Pin<"PIN_B10", Lvttl33, (Drive<8>, PullUp)>,
    ),
    uart: UartPins,
}

#[test]
fn constraints() {
    insta::assert_snapshot!(koel_quartus::emit::<Board>());
}

#[test]
fn circuit_uses_the_checked_generics() {
    assert_eq!(
        verilog::emit(&Board::circuit()),
        verilog::emit(&blink::circuit::<4>())
    );
}
