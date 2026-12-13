#[path = "../examples/adder.rs"]
mod adder_ex;
#[path = "../examples/counter.rs"]
mod counter_ex;
#[path = "../examples/fsm.rs"]
mod fsm_ex;
#[path = "../examples/memory.rs"]
mod memory_ex;
#[path = "../examples/systolic.rs"]
mod systolic_ex;
#[path = "../examples/pipeline.rs"]
mod pipeline_ex;
#[path = "../examples/uart.rs"]
mod uart_ex;

use koel::{Circuit, dut};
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
fn memory_verilog() {
    let c = memory_ex::memory::circuit();
    insta::assert_snapshot!(c.to_verilog());
    lint(&c);
}

#[test]
fn systolic_verilog() {
    let c = systolic_ex::systolic::circuit();
    insta::assert_snapshot!(c.to_verilog());
    lint(&c);
}

#[test]
fn pipeline_verilog() {
    let c = pipeline_ex::pipeline::circuit();
    insta::assert_snapshot!(c.to_verilog());
    lint(&c);
}

#[test]
fn uart_verilog() {
    let c = uart_ex::uart::circuit();
    let v = c.to_verilog();
    assert_eq!(v.matches("(* ASYNC_REG = \"TRUE\" *) reg").count(), 2);
    insta::assert_snapshot!(v);
    lint(&c);
}

#[test]
fn examples_simulate() {
    adder_ex::check();
    counter_ex::check();
    fsm_ex::check();
    memory_ex::check();
    systolic_ex::check();
    pipeline_ex::check();
    uart_ex::check();
}

proptest! {
    #[test]
    fn adder_matches_reference(a in 0u64..16, b in 0u64..16) {
        dut!(dut = adder_ex::adder);
        dut.set("a", a);
        dut.set("b", b);
        dut.eval();
        prop_assert_eq!(dut.get("sum") | dut.get("carry") << 4, a + b);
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

#[test]
fn multi_read_memory_verilog() {
    use koel::prelude::*;
    let c = Circuit::build("multi_read", || {
        let clk = input("clk");
        let mem = Mem::<32, 10>::new(clk);
        let rd = mem.reader();
        output("a", mem.read(input("addr_a")));
        mem.write(input("we"), input("waddr"), input("data"));
        output("b", rd.read_sync(&RegSpec::new(clk), input("addr_b")));
    });
    lint(&c);
}
