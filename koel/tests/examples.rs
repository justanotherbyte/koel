#[path = "../examples/adder.rs"]
mod adder_ex;
#[path = "../examples/counter.rs"]
mod counter_ex;
#[path = "../examples/fsm.rs"]
mod fsm_ex;
#[path = "../examples/memory.rs"]
mod memory_ex;
#[path = "../examples/pipeline.rs"]
mod pipeline_ex;
#[path = "../examples/spi.rs"]
mod spi_ex;
#[path = "../examples/systolic.rs"]
mod systolic_ex;
#[path = "../examples/uart.rs"]
mod uart_ex;

use std::process::Command;

use koel::hdl::{HDLTransformer, SystemVerilog, Verilog};
use koel::{Circuit, Dut, Icarus};
use proptest::prelude::*;

/// Lint with verilator if installed; skip otherwise.
fn lint(c: &Circuit) {
    match Command::new("verilator").arg("--version").output() {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            eprintln!("verilator not found, skipping lint");
            return;
        }
        Err(err) => panic!("cannot run verilator: {err}"),
        Ok(out) => assert!(out.status.success(), "verilator --version failed"),
    }
    let dir = tempfile::tempdir().unwrap();
    let backends: [(&str, &dyn HDLTransformer); 2] = [("v", &Verilog), ("sv", &SystemVerilog)];
    for (extension, backend) in backends {
        let file = dir.path().join(format!("{}.{extension}", c.name));
        std::fs::write(&file, backend.transform(c)).unwrap();
        let out = Command::new("verilator")
            .arg("--lint-only")
            .arg("--language")
            .arg(if extension == "v" {
                "1364-2001"
            } else {
                "1800-2017"
            })
            .arg("-Wall")
            .arg(&file)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "verilator ({extension}): {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    dir.close().unwrap();
}

#[test]
fn adder_verilog() {
    let c = adder_ex::adder::circuit();
    insta::assert_snapshot!(koel::hdl::verilog::emit(&c));
    lint(&c);
}

#[test]
fn rca_verilog() {
    lint(&adder_ex::rca::circuit());
}

#[test]
fn counter_verilog() {
    let c = counter_ex::counter::circuit();
    let sv = koel::hdl::system_verilog::emit(&c);
    assert!(sv.contains("always_ff @(posedge clk)"));
    insta::assert_snapshot!("counter_system_verilog", sv);
    insta::assert_snapshot!(koel::hdl::verilog::emit(&c));
    lint(&c);
}

#[test]
fn fsm_verilog() {
    let c = fsm_ex::fsm::circuit();
    insta::assert_snapshot!(koel::hdl::verilog::emit(&c));
    lint(&c);
}

#[test]
fn memory_verilog() {
    let c = memory_ex::memory::circuit();
    insta::assert_snapshot!("memory_system_verilog", SystemVerilog.transform(&c));
    insta::assert_snapshot!(koel::hdl::verilog::emit(&c));
    lint(&c);
}

#[test]
fn systolic_verilog() {
    let c = systolic_ex::systolic::circuit();
    insta::assert_snapshot!(koel::hdl::verilog::emit(&c));
    lint(&c);
}

#[test]
fn pipeline_verilog() {
    let c = pipeline_ex::pipeline::circuit();
    insta::assert_snapshot!(koel::hdl::verilog::emit(&c));
    lint(&c);
}

#[test]
fn uart_verilog() {
    let c = uart_ex::uart::circuit();
    let v = koel::hdl::verilog::emit(&c);
    assert_eq!(v.matches("(* ASYNC_REG = \"TRUE\" *) reg").count(), 2);
    insta::assert_snapshot!(v);
    lint(&c);
}

#[test]
fn examples_simulate() {
    adder_ex::check();
    adder_ex::check_rca();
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
        let mut dut = Dut::<Icarus>::open(&adder_ex::adder::circuit()).unwrap();
        dut.set("a", a);
        dut.set("b", b);
        dut.eval();
        prop_assert_eq!(dut.get("sum").to_u64() | dut.get("carry").to_u64() << 4, a + b);
    }
}

/// Each thread has its own builder stack; concurrent elaboration must not mix.
#[test]
fn parallel_elaboration_is_isolated() {
    let expected = koel::hdl::verilog::emit(&adder_ex::adder::circuit());
    let handles: Vec<_> = (0..8)
        .map(|_| {
            std::thread::spawn(|| {
                (0..50)
                    .map(|_| koel::hdl::verilog::emit(&adder_ex::adder::circuit()))
                    .collect::<Vec<_>>()
            })
        })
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

#[test]
fn hdl_identifiers_preserve_distinct_names() {
    use koel::prelude::*;
    let c = Circuit::build("ports", || {
        let a: Signal<8> = input("priority");
        let b: Signal<8> = input("a b");
        let c: Signal<8> = input("koel_hex_612062");
        output("data-out", ((a + b) ^ c).named("wire"));
    });
    for source in [Verilog.transform(&c), SystemVerilog.transform(&c)] {
        assert!(source.contains(r"\priority "));
        assert!(source.contains(r"\wire "));
        assert!(source.contains(r"\data-out "));
        assert!(source.contains("koel_hex_612062"));
        assert!(source.contains("koel_hex_6b6f656c5f6865785f363132303632"));
    }
    lint(&c);
}

#[test]
fn escape_module_name() {
    let c = Circuit::build("module", || {});
    assert!(
        SystemVerilog
            .transform(&c)
            .starts_with(r"module \module  (")
    );
}

#[test]
fn spi_transmits_every_byte() {
    spi_ex::check();
}
