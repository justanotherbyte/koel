//! Registers on a clock that an extern module outputs.

use koel::hdl::{HDLTransformer, Output, Verilog};
use koel::prelude::*;
use koel::sim::Simulator;
use std::process::Command;

koel::extern_module! {
    mod pll {
        files: ["tests/pll.v"],
        module: "pll",
        clocks: [clk_in, clk_half, clk_same],
    }
}

#[derive(Domain)]
struct Half;

#[koel::module]
fn counter<D: Domain>(clk: Clock<D>) -> Signal<4, D> {
    reg_fb(&RegSpec::new(clk), |q| q + 1)
}

/// `clk_half` is in a domain of its own, and `clk_same` stays in `Sys`.
#[koel::module]
fn top(clk: Clock, rst: Reset) -> (Signal<4, Half>, Signal<4>) {
    let pll = pll::instance(clk, pll::Inputs { rst });
    let clk_half: Clock<Half> = pll.clk_half;
    let half = counter(clk_half);
    let same = reg(&RegSpec::new(pll.clk_same), pll.count);
    (half, same)
}

fn check<S: Simulator>() {
    #[koel::module]
    fn resettable(clk: Clock, rst: Reset, rst_half: Reset<Half>) -> (Signal<4, Half>, Signal<1>) {
        let pll = pll::instance(clk, pll::Inputs { rst });
        let spec = RegSpec::new(pll.clk_half).reset(rst_half);
        let half = reg_fb(&spec, |q| q + 1);
        let same = reg(&RegSpec::new(pll.clk_same).reset(rst), constant(1));
        (half, same)
    }

    // `clk` is the only clock to drive, so `step` works.
    let mut dut = Dut::<S>::open(&resettable::circuit()).unwrap();
    dut.set("rst", 1);
    dut.set("rst_half", 1);
    dut.step();
    assert_eq!(dut.get("same"), 0);
    dut.set("rst", 0);
    dut.step(); // `clk_half` rises
    assert_eq!(dut.get("same"), 1);
    assert_eq!(dut.get("half"), 0);
    dut.set("rst_half", 0);
    for n in 1..=5 {
        dut.step(); // falls
        assert_eq!(dut.get("half"), n - 1);
        dut.step(); // rises
        assert_eq!(dut.get("half"), n);
    }
}

#[test]
fn derived_clock_on_icarus() {
    check::<Icarus>();
}

#[test]
fn derived_clock_on_verilator() {
    check::<Verilator>();
}

#[test]
fn modules_pass_the_derived_clock_down() {
    let modules = top::modules();
    let v = Verilog.transform(modules.last().unwrap());
    assert!(v.contains("  wire clk_half;"), "{v}");
    assert!(v.contains(".clk(clk_half)"), "{v}");
    assert!(v.contains("always @(posedge clk_same)"), "{v}");

    let dir = tempfile::tempdir().unwrap();
    Verilog
        .write(&modules, Output::Directory(dir.path()))
        .unwrap();
    let out = Command::new("verilator")
        .args(["--lint-only", "--top-module", "top", "-f", "filelist.f"])
        .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/pll.v"))
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// The input clock and the derived one count as two, but the extern module is the reason.
#[test]
#[should_panic(expected = "can't model extern module `pll`")]
fn formal_rejects_the_extern_module_first() {
    koel::formal::btor2::emit(&Circuit::build("t", || {
        let (clk, rst): (Clock, Reset) = (input("clk"), input("rst"));
        let (half, same) = top(clk, rst);
        output("half", half);
        output("same", reg(&RegSpec::new(clk), same));
    }));
}
