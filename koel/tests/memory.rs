use koel::prelude::*;

#[test]
fn independent_reads_survive_write_and_sample_old_data() {
    #[derive(Domain)]
    struct Bus;

    let c = Circuit::build("reads", || {
        let clk: Clock<Bus> = input("clk");
        let spec = RegSpec::new(clk);
        let mem = Mem::<8, 2, Bus>::new(clk);
        let a = input("a");
        let b = input("b");
        let reader = mem.reader();
        let copy = reader;
        output("now_a", mem.read(a));
        output("prev_a", mem.read_sync(&spec, a));
        mem.write(input("we"), a, input("data"));
        output("now_b", reader.read(b));
        output("prev_b", copy.read_sync(&spec, b));
    });
    let mut dut = Dut::<Icarus>::open(&c).unwrap();
    dut.set("we", 1);
    dut.set("a", 3);
    dut.set("data", 42);
    dut.step();
    dut.set("b", 3);
    dut.set("data", 99);
    dut.step();
    assert_eq!(dut.get("prev_a"), 42);
    assert_eq!(dut.get("prev_b"), 42);
    assert_eq!(dut.get("now_a"), 99);
    assert_eq!(dut.get("now_b"), 99);
    dut.set("a", 1);
    dut.set("data", 7);
    dut.step();
    assert_eq!(dut.get("now_a"), 7);
    assert_eq!(dut.get("now_b"), 99);
    assert_eq!(dut.get("prev_b"), 99);
}

#[test]
fn read_modify_write_keeps_distinct_memories() {
    let c = Circuit::build("feedback", || {
        let clk = input("clk");
        let addr = input("addr");
        for (name, delta) in [("a", 1), ("b", 2)] {
            let mem = Mem::<8, 4>::new(clk);
            let old = mem.read(addr);
            mem.write(constant(1), addr, old + constant(delta));
            output(name, old);
        }
    });
    // Unwritten words read 0 on Verilator (X on Icarus), so each memory counts from 0.
    let mut dut = Dut::<Verilator>::open(&c).unwrap();
    dut.step();
    dut.step();
    assert_eq!(dut.get("a"), 2);
    assert_eq!(dut.get("b"), 4);
}

#[test]
#[should_panic(expected = "memory")]
fn unconnected_write_port_is_rejected() {
    Circuit::build("missing_write", || {
        let mem = Mem::<8, 4>::new(input("clk"));
        output("data", mem.read(input("addr")));
    });
}
