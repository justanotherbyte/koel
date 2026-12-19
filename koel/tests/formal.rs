//! btor2 lowering and formal checks.

#[path = "../examples/counter.rs"]
mod counter_ex;
#[path = "../examples/fsm.rs"]
mod fsm_ex;
#[path = "../examples/memory.rs"]
mod memory_ex;
#[path = "../examples/sram.rs"]
mod sram_ex;

use std::process::Command;

use koel::Circuit;
use koel::formal::btor2;
use koel::prelude::*;

/// Parse and randomly simulate the model with `btorsim` if it is installed.
fn btorsim(model: &btor2::Btor2) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("model.btor2");
    std::fs::write(&file, &model.text).unwrap();
    match Command::new("btorsim").args(["-r", "5"]).arg(&file).output() {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            eprintln!("btorsim not found, skipping");
        }
        Err(err) => panic!("cannot run btorsim: {err}"),
        Ok(out) => assert!(
            out.status.success(),
            "btorsim: {}\n{}",
            String::from_utf8_lossy(&out.stderr),
            model.text
        ),
    }
}

fn snapshot(name: &str, c: &Circuit) {
    let m = btor2::emit(c);
    btorsim(&m);
    insta::assert_snapshot!(name, m.text);
}

#[test]
fn counter_btor2() {
    snapshot("counter_btor2", &counter_ex::counter::circuit());
}

#[test]
fn fsm_btor2() {
    snapshot("fsm_btor2", &fsm_ex::fsm::circuit());
}

#[test]
fn memory_btor2() {
    snapshot("memory_btor2", &memory_ex::memory::circuit());
}

#[test]
fn properties_btor2() {
    let c = Circuit::build("props", || {
        let spec = RegSpec::new(input("clk")).reset(input("rst"));
        let a: Signal<4> = input("a");
        let p = koel::formal::props(&spec);
        p.assert("a_small", a.lt(9));
        p.assume("a_odd", a.bit(0));
        p.cover("a_seven", a.eq(7));
    });
    let m = btor2::emit(&c);
    btorsim(&m);
    assert_eq!(m.bads, ["a_small"]);
    insta::assert_snapshot!("properties_btor2", m.text);
    let m = btor2::emit_cover(&c, "a_seven");
    btorsim(&m);
    assert_eq!(m.bads, ["a_seven"]);
    assert!(m.text.contains("constraint"), "{}", m.text);
}

#[test]
fn every_op_lowers() {
    let dir = tempfile::tempdir().unwrap();
    let hex = dir.path().join("rom.hex");
    std::fs::write(&hex, "// words\n01 02 /* skip */ @3 ff\n").unwrap();
    let c = Circuit::build("ops", || {
        let spec = RegSpec::new(input("clk"));
        let a: Signal<8> = input("a");
        let b: Signal<70> = input("b");
        let i: Signal<2> = input("i");
        let big: Signal<4> = input("big");
        let rom = Mem::<8, 2>::rom(&hex);
        output("shl", a << 3);
        output("shr_all", a >> 9);
        output("bit_narrow", a.bit(i));
        output("bit_wide", i.bit(big));
        output("wide", b + b.bits::<70>(69, 0));
        output("ext", a.sext::<12>() ^ a.zext::<12>());
        let joined: Signal<18> = cat!(a, i, a);
        output("cat", joined);
        output("rom", rom.read(i));
        output("r", reg(&spec, a - 1));
    });
    btorsim(&btor2::emit(&c));
}

#[test]
#[should_panic(expected = "koel: formal checks support one clock, `two` has 2: c1, c2")]
fn two_clocks_rejected() {
    let c = Circuit::build("two", || {
        let a: Signal<1> = input("a");
        output("x", reg(&RegSpec::new(input("c1")), a));
        output("y", reg(&RegSpec::new(input("c2")), a));
    });
    btor2::emit(&c);
}

#[test]
#[should_panic(expected = "koel: formal checks can't model extern module `sync_ram`")]
fn extern_module_rejected() {
    btor2::emit(&sram_ex::sram::circuit());
}
