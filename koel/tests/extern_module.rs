#[path = "../examples/sram.rs"]
mod sram_ex;

use koel::prelude::*;
use sram_ex::{sram, sync_ram};

#[test]
fn verilog_instantiates_without_defining() {
    let v = koel::hdl::verilog::emit(&sram::circuit());
    assert!(v.contains("sync_ram u_sync_ram (") && v.contains("sync_ram u_sync_ram_1 ("));
    assert!(v.contains(".dout(dout_1)"), "{v}");
    assert!(!v.contains("module sync_ram"), "{v}");
}

#[test]
fn sram_on_icarus() {
    sram_ex::check::<Icarus>();
}

#[test]
fn sram_on_verilator() {
    sram_ex::check::<Verilator>();
}

// The instance's clock is the only clock, so `step` must find it there.
#[koel::module]
fn bare(clk: Clock, we: Signal<1>, addr: Signal<4>, din: Signal<8>) -> Signal<8> {
    sync_ram::instance(
        clk,
        sync_ram::Inputs {
            en: constant(1),
            we,
            addr,
            din,
        },
    )
    .dout
}

#[koel::test(bare)]
fn instance_clock_drives_step(dut: &mut Dut<Icarus>) {
    dut.set("we", 1);
    dut.set("addr", 3);
    dut.set("din", 0x5a);
    dut.step();
    dut.set("we", 0);
    dut.step();
    assert_eq!(dut.get("out"), 0x5a);
}
