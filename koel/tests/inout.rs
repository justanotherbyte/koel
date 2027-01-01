//! Bidirectional ports: HDL output, resolution on both simulators, and passing them on.

use koel::hdl::{HDLTransformer, Output, SystemVerilog, Verilog};
use koel::prelude::*;
use koel::sim::Simulator;
use std::process::Command;

koel::extern_module! {
    mod iobuf {
        files: ["tests/iobuf.v"],
        module: "iobuf",
    }
}

#[koel::module]
fn bus<const W: usize>(we: Signal<1>, wdata: Signal<W>, dq: Inout<W>) -> Signal<W> {
    let rdata = dq.q();
    dq.drive(we, wdata);
    rdata
}

#[test]
fn prints_a_tristate_driver() {
    let c = bus::circuit::<8>();
    for hdl in [Verilog.transform(&c), SystemVerilog.transform(&c)] {
        assert!(hdl.contains("  inout wire [7:0] dq"), "{hdl}");
        assert!(hdl.contains("  assign dq = we ? wdata : 8'bz;"), "{hdl}");
    }
}

fn check_bus<S: Simulator, const W: usize>(high: Bits) {
    let mut dut = Dut::<S>::open(&bus::circuit::<W>()).unwrap();
    dut.set("wdata", 0x35);
    dut.set("dq", high.clone());
    dut.eval();
    assert_eq!(dut.get("out"), high);
    assert_eq!(dut.get("dq"), high);

    dut.release("dq");
    dut.set("we", 1);
    dut.eval();
    assert_eq!(dut.get("out"), 0x35);
    assert_eq!(dut.get("dq"), 0x35);

    // Driven again after a release.
    dut.set("we", 0);
    dut.set("dq", 0x12);
    dut.eval();
    assert_eq!(dut.get("out"), 0x12);
}

#[test]
fn bus_on_icarus() {
    check_bus::<Icarus, 8>(Bits::ones(8));
    check_bus::<Icarus, 100>(Bits::ones(100));
}

#[test]
fn bus_on_verilator() {
    check_bus::<Verilator, 8>(Bits::ones(8));
    check_bus::<Verilator, 100>(Bits::ones(100));
}

/// An inout starts released, and koel reports what each simulator makes of that.
#[test]
fn undriven_pin_reads_as_the_simulator_says() {
    let c = bus::circuit::<8>();
    let mut dut = Dut::<Icarus>::open(&c).unwrap();
    dut.eval();
    assert_eq!(dut.get("dq"), Logic::Unknown("zz".into()));
    let mut dut = Dut::<Verilator>::open(&c).unwrap();
    dut.eval();
    assert_eq!(dut.get("dq"), 0);
}

#[koel::test(bus::<8>)]
#[should_panic(expected = "`we` is not an inout port")]
fn release_needs_an_inout(dut: &mut Dut<Icarus>) {
    dut.release("we");
}

/// Open drain on an unclocked pin, with no return value.
#[koel::module]
fn stretch(clk: Clock, rst: Reset, scl: Inout<1, Async>) {
    let spec = RegSpec::new(clk).reset(rst);
    let level = sync2(&spec, scl.q());
    let low = reg(&spec, level);
    scl.drive(low, 0);
}

#[derive(Interface)]
struct Pads {
    a: Inout<1, Async>,
    b: Inout<1, Async>,
}

/// One pad goes to a module and one to an extern cell.
#[koel::module]
fn pads(clk: Clock, rst: Reset, t: Signal<1>, i: Signal<1>, pad: Pads) -> Signal<1> {
    stretch(clk, rst, pad.a);
    iobuf::instance(iobuf::Inputs {
        I: i,
        T: t,
        IO: pad.b,
    })
    .O
}

fn check_pads<S: Simulator>() {
    let mut dut = Dut::<S>::open(&pads::circuit()).unwrap();
    dut.set("t", 1);
    dut.set("pad_a", 1);
    dut.set("pad_b", 1);
    dut.set("rst", 1);
    dut.step();
    dut.set("rst", 0);
    assert_eq!(dut.get("out"), 1);
    dut.step();
    dut.step();
    assert_eq!(dut.get("pad_a"), 1);
    // `low` loads on the next edge, so let go first.
    dut.release("pad_a");
    dut.release("pad_b");
    dut.set("t", 0);
    dut.step();
    assert_eq!(dut.get("low"), 1);
    assert_eq!(dut.get("pad_a"), 0);
    assert_eq!(dut.get("pad_b"), 0);
    dut.set("i", 1);
    dut.eval();
    assert_eq!(dut.get("pad_b"), 1);
}

#[test]
fn pads_on_icarus() {
    check_pads::<Icarus>();
}

#[test]
fn pads_on_verilator() {
    check_pads::<Verilator>();
}

#[test]
fn modules_connect_the_pin_to_the_child() {
    let modules = pads::modules();
    let [child, top] = &modules[..] else {
        panic!("{} modules", modules.len());
    };
    let (child, top) = (Verilog.transform(child), Verilog.transform(top));
    assert!(child.contains("assign scl = low ?"), "{child}");
    assert!(top.contains("inout wire pad_a"), "{top}");
    assert!(top.contains(".scl(pad_a)"), "{top}");
    assert!(top.contains(".IO(pad_b)"), "{top}");
    assert!(!top.contains("assign pad_"), "{top}");

    let dir = tempfile::tempdir().unwrap();
    Verilog
        .write(&modules, Output::Directory(dir.path()))
        .unwrap();
    let out = Command::new("verilator")
        .args(["--lint-only", "--top-module", "pads", "-f", "filelist.f"])
        .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/iobuf.v"))
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[koel::module]
fn read_only(pin: Inout<4>) -> Signal<4> {
    pin.q()
}

#[test]
fn undriven_inout_gets_no_assign() {
    let v = Verilog.transform(&read_only::circuit());
    assert!(v.contains("inout wire [3:0] pin"), "{v}");
    assert!(!v.contains("assign pin"), "{v}");
}

#[koel::module]
fn feedback(en: Signal<1>, pin: Inout<1>) {
    let inverted = !pin.q();
    pin.drive(en, inverted);
}

#[test]
#[should_panic(expected = "combinational loop")]
fn loop_through_the_pin_is_rejected() {
    feedback::circuit();
}

#[test]
#[should_panic(expected = "can't model inout port `dq`")]
fn formal_rejects_inout() {
    koel::formal::btor2::emit(&bus::circuit::<8>());
}
