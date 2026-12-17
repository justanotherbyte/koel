//! Both simulator backends behind `Dut`, and `#[koel::test]`.
use koel::prelude::*;

#[koel::module]
fn counter(clk: Clock, rst: Reset, en: Signal<1>) -> Signal<8> {
    let spec = RegSpec::new(clk).reset(rst);
    let count = reg_fb(&spec, |q: Signal<8>| q + 1).enable(en);
    count
}

#[koel::module]
fn decade(clk: Clock, rst: Reset, en: Signal<1>) -> (Signal<8>, Signal<1>) {
    let count = Reg::<8>::new(&RegSpec::new(clk).reset(rst))
        .enable(en)
        .reset_to(7);
    let q = count.q();
    let done = q == 9;
    count.assign_fb(|q| mux(done, 0, q + 1));
    (q, done)
}

#[koel::test(decade)]
fn assign_fb_feeds_back_output(dut: &mut Dut<Icarus>) {
    dut.set("rst", 1);
    dut.set("en", 0);
    dut.step();
    dut.set("rst", 0);
    dut.step();
    assert_eq!(dut.get("q"), 7, "holds the reset value without en");
    dut.set("en", 1);
    for want in [8, 9, 0, 1] {
        dut.step();
        assert_eq!(dut.get("q"), want);
        assert_eq!(dut.get("done"), u64::from(want == 9));
    }
}

#[koel::module]
fn add<const N: usize>(a: Signal<N>, b: Signal<N>) -> Signal<N> {
    a + b
}

fn counts<S: koel::sim::Simulator>(dut: &mut Dut<S>) {
    dut.set("rst", 1);
    dut.step();
    dut.set("rst", 0);
    dut.set("en", 1);
    for i in 1..=300u64 {
        dut.step();
        assert_eq!(dut.get("out"), i % 256);
    }
    // Internal nodes: `count + 1`.
    assert_eq!(dut.get("_t1"), 301 % 256);
}

#[koel::test(counter)]
fn counter_on_icarus(dut: &mut Dut<Icarus>) {
    counts(dut);
}

#[koel::test(counter)]
fn counter_on_verilator(dut: &mut Dut<Verilator>) {
    counts(dut);
}

#[koel::test(add::<16>)]
fn generic_module_on_verilator(dut: &mut Dut<Verilator>) {
    dut.set("a", 0xffff);
    dut.set("b", 2);
    dut.eval();
    assert_eq!(dut.get("out"), 1);
}

#[koel::test(counter)]
#[should_panic(expected = "no signal named `nope`")]
fn unknown_name_panics(dut: &mut Dut<Icarus>) {
    dut.get("nope");
}

#[koel::test(counter)]
fn icarus_reports_x_before_reset(dut: &mut Dut<Icarus>) {
    assert_eq!(dut.get("out"), Logic::Unknown("xx".into()));
}

#[koel::test(counter)]
fn verilator_zeroes_registers(dut: &mut Dut<Verilator>) {
    assert_eq!(dut.get("out"), 0);
}

/// Escaped and keyword names reach the same signals on both backends.
fn odd_names() -> Circuit {
    Circuit::build("module", || {
        let a: Signal<8> = input("priority");
        let b: Signal<8> = input("a b");
        let c: Signal<64> = input("wide");
        output("data-out", (a + b).named("wire"));
        output("wide_out", !c);
    })
}

fn check_odd_names<S: koel::sim::Simulator>() {
    let mut dut = Dut::<S>::open(&odd_names()).unwrap();
    dut.set("priority", 200);
    dut.set("a b", 100);
    dut.set("wide", 0x0123_4567_89ab_cdef);
    dut.eval();
    assert_eq!(dut.get("data-out"), 44);
    assert_eq!(dut.get("wire"), 44);
    assert_eq!(dut.get("wide_out"), !0x0123_4567_89ab_cdefu64);
}

#[test]
fn odd_names_on_icarus() {
    check_odd_names::<Icarus>();
}

#[test]
fn odd_names_on_verilator() {
    check_odd_names::<Verilator>();
}

#[test]
fn two_clocks_tick_independently() {
    #[derive(Domain)]
    struct Fast;
    #[derive(Domain)]
    struct Slow;

    let c = Circuit::build("clocks", || {
        let fast: Clock<Fast> = input("fast");
        let slow: Clock<Slow> = input("slow");
        let f = reg_fb(
            &RegSpec::new(fast).reset(input("rf")),
            |q: Signal<4, Fast>| q + 1,
        );
        let s = reg_fb(
            &RegSpec::new(slow).reset(input("rs")),
            |q: Signal<4, Slow>| q + 1,
        );
        output("f", f);
        output("s", s);
    });
    let mut dut = Dut::<Verilator>::open(&c).unwrap();
    dut.set("rf", 1);
    dut.set("rs", 1);
    dut.tick("fast");
    dut.tick("slow");
    dut.set("rf", 0);
    dut.set("rs", 0);
    for _ in 0..3 {
        dut.tick("fast");
    }
    dut.tick("slow");
    assert_eq!(dut.get("f"), 3);
    assert_eq!(dut.get("s"), 1);
}

#[test]
#[should_panic(expected = "needs exactly one clock")]
fn step_rejects_two_clocks() {
    let c = Circuit::build("clocks", || {
        let a = RegSpec::new(input("a"));
        let b = RegSpec::new(input("b"));
        let d: Signal<1> = input("d");
        let e: Signal<1> = input("e");
        output("x", reg(&a, d));
        output("y", reg(&b, e));
    });
    Dut::<Icarus>::open(&c).unwrap().step();
}

/// Two models of one circuit on two threads: the shim must keep their contexts apart.
#[test]
fn verilator_models_run_on_parallel_threads() {
    let handles: Vec<_> = (0..4)
        .map(|_| {
            std::thread::spawn(|| {
                let mut dut = Dut::<Verilator>::open(&counter::circuit()).unwrap();
                counts(&mut dut);
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }
}

#[koel::module]
fn reset_sources(clk: Clock, rst_n: Signal, soft_reset: Reset, d: Signal) -> (Signal, Signal) {
    let spec = RegSpec::new(clk);
    let external = reg(&spec.reset(!rst_n), d);
    let combined = reg(&spec.reset(!rst_n | soft_reset), d);
    (external, combined)
}

#[koel::test(reset_sources)]
fn reset_expressions_are_sampled_on_the_rising_edge(dut: &mut Dut<Icarus>) {
    dut.set("d", 1);
    dut.set("rst_n", 1);
    dut.set("soft_reset", 0);
    dut.step();
    assert_eq!(dut.get("external"), 1);
    assert_eq!(dut.get("combined"), 1);

    dut.set("soft_reset", 1);
    dut.eval();
    assert_eq!(dut.get("combined"), 1);
    dut.step();
    assert_eq!(dut.get("external"), 1);
    assert_eq!(dut.get("combined"), 0);

    dut.set("soft_reset", 0);
    dut.set("rst_n", 0);
    dut.eval();
    assert_eq!(dut.get("external"), 1);
    dut.step();
    assert_eq!(dut.get("external"), 0);
    assert_eq!(dut.get("combined"), 0);
}

/// Run the counter 4 clocks into a VCD and return the file once the `Dut` is dropped.
fn counter_vcd<S: koel::sim::Simulator>() -> String {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("wave.vcd");
    {
        let mut dut = Dut::<S>::open_vcd(&counter::circuit(), &path).unwrap();
        dut.set("rst", 1);
        dut.step();
        dut.set("rst", 0);
        dut.set("en", 1);
        for _ in 0..4 {
            dut.step();
        }
        assert_eq!(dut.get("out"), 4);
    }
    std::fs::read_to_string(&path).unwrap()
}

/// 1ns per eval, the `out` port and an internal node, and 10 evals: timestamps up to #9.
fn assert_counter_vcd(vcd: &str) {
    let one_ns = vcd.contains("$timescale 1ns $end") || vcd.contains("$timescale\n\t1ns\n$end");
    assert!(one_ns, "timescale is not 1ns:\n{vcd}");
    for var in [" out ", " _t1 "] {
        assert!(vcd.contains(var), "no `{var}` variable:\n{vcd}");
    }
    assert!(vcd.lines().any(|l| l == "#9"), "no time 9:\n{vcd}");
}

#[test]
fn icarus_dumps_a_vcd() {
    assert_counter_vcd(&counter_vcd::<Icarus>());
}

#[test]
fn verilator_dumps_a_vcd() {
    assert_counter_vcd(&counter_vcd::<Verilator>());
}
