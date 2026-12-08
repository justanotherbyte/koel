#[path = "../examples/adder.rs"]
mod adder_ex;
#[path = "../examples/counter.rs"]
mod counter_ex;
#[path = "../examples/fsm.rs"]
mod fsm_ex;

use koel::{Circuit, Sim};
use proptest::prelude::*;
use std::process::Command;

/// Lint with verilator if installed; skip otherwise.
fn lint(c: &Circuit) {
    if Command::new("verilator").arg("--version").output().is_err() {
        eprintln!("verilator not found, skipping lint");
        return;
    }
    let dir = std::env::temp_dir().join(format!("koel-lint-{}-{}", std::process::id(), c.name));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join(format!("{}.v", c.name));
    std::fs::write(&file, c.to_verilog()).unwrap();
    let out = Command::new("verilator").arg("--lint-only").arg("-Wall").arg(&file).output().unwrap();
    std::fs::remove_dir_all(&dir).ok();
    assert!(out.status.success(), "verilator:\n{}", String::from_utf8_lossy(&out.stderr));
}

#[test]
fn adder_verilog() {
    let c = adder_ex::adder::circuit();
    insta::assert_snapshot!(c.to_verilog());
    lint(&c);
}

#[test]
fn counter_verilog() {
    let c = counter_ex::counter::circuit();
    insta::assert_snapshot!(c.to_verilog());
    lint(&c);
}

#[test]
fn fsm_verilog() {
    let c = fsm_ex::fsm::circuit();
    insta::assert_snapshot!(c.to_verilog());
    lint(&c);
}

#[test]
fn examples_simulate() {
    adder_ex::check();
    counter_ex::check();
    fsm_ex::check();
}

proptest! {
    #[test]
    fn adder_matches_reference(a in 0u64..16, b in 0u64..16) {
        let c = adder_ex::adder::circuit();
        let mut sim = Sim::new(&c);
        sim.set("a", a);
        sim.set("b", b);
        sim.eval();
        prop_assert_eq!(sim.get("sum") | sim.get("carry") << 4, a + b);
    }
}

/// Each thread has its own builder stack; concurrent elaboration must not mix.
#[test]
fn parallel_elaboration_is_isolated() {
    let expected = adder_ex::adder::circuit().to_verilog();
    let handles: Vec<_> = (0..8)
        .map(|_| std::thread::spawn(|| (0..50).map(|_| adder_ex::adder::circuit().to_verilog()).collect::<Vec<_>>()))
        .collect();
    for h in handles {
        assert!(h.join().unwrap().iter().all(|v| *v == expected));
    }
}
