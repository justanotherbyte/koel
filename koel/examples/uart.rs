//! UART RX and TX, 8N1, generic over the clock domain. `uart` loops RX back to TX.
//! No 16x oversampling and no start-bit glitch check: RX samples once mid-bit.
use koel::prelude::*;

/// Cycles per bit in the `uart` module. 100 MHz / 115200 is 868; tests use a small value.
pub const CLKS_PER_BIT: u64 = 8;

#[derive(Bundle)]
struct RxState<D> {
    /// Set once the line has been seen idle (high), so reset can't fake a start bit.
    armed: Signal<1, D>,
    busy: Signal<1, D>,
    /// Cycles until the next sample point.
    baud: Signal<16, D>,
    /// 0 = start, 1..=8 = data, 9 = stop.
    bit: Signal<4, D>,
    shift: Signal<8, D>,
}

pub fn uart_rx<D: Domain, const CLKS: u64>(spec: &RegSpec<D>, pin: Signal<1, Async>) -> Stream<8, D> {
    let rx = sync2(spec, pin);
    let s = reg_fb(spec, |s: RxState<D>| {
        let start = s.armed & !s.busy & !rx; // idle high, low = start bit
        let tick = s.busy & s.baud.eq(constant(0));
        let last = s.bit.eq(constant(9));
        let data_bit = !s.bit.eq(constant(0)) & s.bit.lt(constant(9));
        RxState {
            armed: s.armed | rx,
            busy: mux(start, constant(1), mux(tick & last, constant(0), s.busy)),
            // first sample lands mid start bit
            baud: mux(start, constant(CLKS / 2), mux(tick, constant(CLKS - 1), s.baud - constant(1))),
            bit: mux(start, constant(0), mux(tick, s.bit + constant(1), s.bit)),
            // LSB first: shift in at the top
            shift: mux(tick & data_bit, rx.concat(s.shift.bits::<7>(7, 1)), s.shift),
        }
    });
    let valid = s.busy & s.baud.eq(constant(0)) & s.bit.eq(constant(9)) & rx; // stop bit must be high
    Stream { valid, data: s.shift }
}

#[derive(Bundle)]
struct TxState<D> {
    busy: Signal<1, D>,
    baud: Signal<16, D>,
    bit: Signal<4, D>,
    /// {stop, data, start}, sent LSB first.
    frame: Signal<10, D>,
}

#[allow(dead_code)] // `ready` is unused by the loopback
pub struct TxOut<D> {
    pub pin: Signal<1, D>,
    pub ready: Signal<1, D>,
}

/// Sends `input.data` when `input.valid` is high and `ready` is high; other words are dropped.
pub fn uart_tx<D: Domain, const CLKS: u64>(spec: &RegSpec<D>, input: Stream<8, D>) -> TxOut<D> {
    let s = reg_fb(spec, |s: TxState<D>| {
        let load = input.valid & !s.busy;
        let tick = s.busy & s.baud.eq(constant(0));
        let last = s.bit.eq(constant(9));
        let one: Signal<1, D> = constant(1);
        let framed: Signal<9, D> = one.concat(input.data);
        TxState {
            busy: mux(load, constant(1), mux(tick & last, constant(0), s.busy)),
            baud: mux(load | tick, constant(CLKS - 1), s.baud - constant(1)),
            bit: mux(load, constant(0), mux(tick, s.bit + constant(1), s.bit)),
            frame: mux(load, framed.concat(constant::<1, D>(0)), mux(tick, one.concat(s.frame.bits::<9>(9, 1)), s.frame)),
        }
    });
    TxOut { pin: mux(s.busy, s.frame.bit(0), constant(1)), ready: !s.busy }
}

#[koel::module(outputs(txd))]
pub fn uart(clk: Clock, rst: Reset, rxd: Signal<1, Async>) -> Signal<1> {
    let spec = RegSpec::new(clk).reset(rst);
    let bytes = uart_rx::<Sys, CLKS_PER_BIT>(&spec, rxd);
    uart_tx::<Sys, CLKS_PER_BIT>(&spec, bytes).pin
}

/// Drive `bytes` into `rxd` with one idle bit between frames, decode `txd`, expect an echo.
pub fn check() {
    dut!(dut = uart);
    dut.set("rst", 1);
    dut.step();
    dut.set("rst", 0);
    dut.set("rxd", 1);

    let sent = [0x00, 0xff, 0x55, 0xa5, 0x3c, 0x81];
    let mut line = Vec::new(); // txd, one sample per cycle
    let mut drive = |dut: &mut Dut, level: u64| {
        for _ in 0..CLKS_PER_BIT {
            dut.set("rxd", level);
            dut.step();
            line.push(dut.get("txd"));
        }
    };
    drive(&mut dut, 1); // idle line arms RX
    for &b in &sent {
        drive(&mut dut, 0);
        for i in 0..8 {
            drive(&mut dut, (b >> i) & 1);
        }
        drive(&mut dut, 1);
        drive(&mut dut, 1);
    }
    for _ in 0..12 {
        drive(&mut dut, 1);
    }

    // Decode: find each falling edge, sample mid-bit.
    let n = CLKS_PER_BIT as usize;
    let mut got = Vec::new();
    let mut i = 1;
    while i + 10 * n <= line.len() {
        if line[i - 1] == 1 && line[i] == 0 {
            let at = |bit: usize| line[i + bit * n + n / 2];
            assert_eq!(at(0), 0, "start bit");
            assert_eq!(at(9), 1, "stop bit");
            got.push((1..=8).fold(0, |acc, k| acc | at(k) << (k - 1)));
            i += 10 * n;
        } else {
            i += 1;
        }
    }
    assert_eq!(got, sent);
}

#[allow(dead_code)]
fn main() {
    print!("{}", uart::circuit().to_verilog());
    check();
    println!("// simulation passed");
}
