//! One byte per transaction, mode 0, MSB first, transmit only.
use koel::prelude::*;

// ANCHOR: design
#[derive(Interface)]
pub struct SpiOut {
    pub cs_n: Signal<1>,
    pub sclk: Signal<1>,
    pub mosi: Signal<1>,
}

#[koel::module]
pub fn spi(clk: Clock, rst: Reset, start: Signal<1>, data: Signal<8>) -> SpiOut {
    let spec = RegSpec::new(clk).reset(rst);
    let phase = Reg::<5>::new(&spec);
    let p = phase.q();
    let idle = p.eq(0);
    let load = idle & start;
    let next = when! { idle => start.zext::<5>(), p.eq(16) => 0, _ => p + 1 };
    phase.assign(next);

    // Register the pins so counter transitions cannot glitch either output.
    let cs_n = reg(&spec, next.eq(0)).reset_to(1);
    let high = reg(&spec, p.bit(0)); // Every odd phase leads to a high phase.

    let word = reg_fb(&spec, |q: Signal<8>| mux(load, data, q << 1)).enable(load | high);
    SpiOut {
        cs_n,
        sclk: high,
        mosi: word.bit(7),
    }
}
// ANCHOR_END: design

pub fn check() {
    let mut dut = Dut::<Icarus>::open(&spi::circuit()).unwrap();
    dut.set("rst", 1);
    dut.step();
    assert_eq!(dut.get("cs_n"), 1);
    assert_eq!(dut.get("sclk"), 0);
    dut.set("rst", 0);
    for byte in 0..=255u64 {
        dut.set("start", 1);
        dut.set("data", byte);
        dut.step();
        dut.set("start", 0);
        dut.set("data", 0);
        for bit in (0..8).rev() {
            for level in [0, 1] {
                assert_eq!(dut.get("cs_n"), 0);
                assert_eq!(dut.get("sclk"), level);
                assert_eq!(dut.get("mosi"), (byte >> bit) & 1);
                // A second request halfway through must not reload the byte.
                dut.set("start", u64::from(bit == 4 && level == 1));
                dut.step();
            }
        }
        assert_eq!(dut.get("cs_n"), 1);
        assert_eq!(dut.get("sclk"), 0);
    }
}

#[allow(dead_code)]
fn main() {
    print!("{}", koel::hdl::verilog::emit(&spi::circuit()));
    check();
    println!("// simulation passed");
}
