//! 32 × 8 RAM from two instances of an extern 16 × 8 macro, like an SRAM hard macro.
//! Read data arrives the cycle after the address, because the macro registers it.
use koel::prelude::*;

koel::extern_module! {
    /// The macro. Ports come from `sync_ram.v`, read by yosys at compile time.
    pub mod sync_ram {
        files: ["examples/sync_ram.v"],
        module: "sync_ram",
        clocks: [clk],
    }
}

#[koel::module]
pub fn sram(clk: Clock, we: Signal<1>, addr: Signal<5>, din: Signal<8>) -> Signal<8> {
    let bank = addr.bit(4);
    let low = addr.bits::<4>(3, 0);
    let b0 = sync_ram::instance(
        clk,
        sync_ram::Inputs {
            en: !bank,
            we,
            addr: low,
            din,
        },
    );
    let b1 = sync_ram::instance(
        clk,
        sync_ram::Inputs {
            en: bank,
            we,
            addr: low,
            din,
        },
    );
    // The read answers next cycle, so pick the bank by last cycle's address.
    let bank_q = reg(&RegSpec::new(clk), bank);
    mux(bank_q, b1.dout, b0.dout)
}

/// Write every word, then read each back one cycle later.
pub fn check<S: koel::sim::Simulator>() {
    let mut dut = Dut::<S>::open(&sram::circuit()).unwrap();
    dut.set("we", 1);
    for addr in 0..32u64 {
        dut.set("addr", addr);
        dut.set("din", 0x40 + addr);
        dut.step();
    }
    dut.set("we", 0);
    for addr in 0..32u64 {
        dut.set("addr", addr);
        dut.step();
        assert_eq!(dut.get("out"), 0x40 + addr, "addr {addr}");
    }
}

#[allow(dead_code)]
fn main() {
    print!("{}", koel::hdl::verilog::emit(&sram::circuit()));
    check::<Icarus>();
    println!("// simulation passed");
}
