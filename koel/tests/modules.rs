//! `modules()`: one circuit per `#[koel::module]`.

use koel::hdl::{HDLTransformer, Output, SystemVerilog, Verilog};
use koel::prelude::*;
use std::process::Command;

fn names(modules: &[Circuit]) -> Vec<&str> {
    modules.iter().map(|c| c.name.as_str()).collect()
}

/// Prove with yosys that the split files act like the flat circuit for the first cycles.
fn assert_equivalent(flat: &Circuit, modules: &[Circuit]) {
    let dir = tempfile::tempdir().unwrap();
    let rtl = dir.path().join("rtl");
    let flat = std::slice::from_ref(flat);
    Verilog
        .write(flat, Output::File(&dir.path().join("flat.v")))
        .unwrap();
    Verilog.write(modules, Output::Directory(&rtl)).unwrap();
    let files: Vec<String> = std::fs::read_to_string(rtl.join("filelist.f"))
        .unwrap()
        .lines()
        .map(|f| format!("rtl/{f}"))
        .collect();
    let script = format!(
        "read_verilog flat.v; rename {} gold; read_verilog {}; rename {} gate; \
         hierarchy -check; proc; flatten; miter -equiv -make_assert -flatten gold gate miter; \
         hierarchy -top miter; \
         sat -verify -prove-asserts -tempinduct-baseonly -maxsteps 8 -set-init-zero miter",
        flat[0].name,
        files.join(" "),
        modules.last().unwrap().name,
    );
    let out = Command::new("yosys")
        .args(["-q", "-p", &script])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

/// `chain` leaves an output of `stage` unread, which must not be a missing pin.
fn assert_lints(modules: &[Circuit]) {
    let dir = tempfile::tempdir().unwrap();
    Verilog
        .write(modules, Output::Directory(dir.path()))
        .unwrap();
    let out = Command::new("verilator")
        .args(["--lint-only", "-f", "filelist.f", "--top-module"])
        .arg(&modules.last().unwrap().name)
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
fn inc(a: Signal<4>) -> Signal<4> {
    a + 1
}

#[koel::module]
fn twice(x: Signal<4>) -> Signal<4> {
    let y = inc(x);
    inc(y)
}

#[test]
fn repeated_module_is_defined_once_and_instantiated_twice() {
    let modules = twice::modules();
    assert_eq!(names(&modules), ["inc", "twice"]);
    insta::assert_snapshot!(Verilog.transform(&modules[1]));
    assert_equivalent(&twice::circuit(), &modules);
}

#[test]
fn directory_gets_one_file_per_module() {
    let dir = tempfile::tempdir().unwrap();
    SystemVerilog
        .write(&twice::modules(), Output::Directory(dir.path()))
        .unwrap();
    let list = std::fs::read_to_string(dir.path().join("filelist.f")).unwrap();
    assert_eq!(list, "inc.sv\ntwice.sv\n");
}

#[test]
fn circuit_stays_flat() {
    assert!(!koel::hdl::verilog::emit(&twice::circuit()).contains("u_inc"));
}

#[koel::module]
fn delay<const W: usize, D: Domain>(clk: Clock<D>, d: Signal<W, D>) -> Signal<W, D> {
    reg(&RegSpec::new(clk), d)
}

/// The generics belong to `delay`, so this name gets no suffix.
#[koel::module]
fn delays(clk: Clock, a: Signal<8>, b: Signal<2>) -> (Signal<8>, Signal<2>) {
    let x = delay(clk, a);
    let y = delay(clk, b);
    (x, y)
}

#[koel::module]
fn delay_twice<const W: usize>(clk: Clock, d: Signal<W>) -> Signal<W> {
    delay(clk, delay(clk, d))
}

#[test]
fn const_arguments_name_only_the_module_that_declares_them() {
    let modules = delays::modules();
    assert_eq!(names(&modules), ["delay_8", "delay_2", "delays"]);
    assert_equivalent(&delays::circuit(), &modules);

    let modules = delay_twice::modules::<8>();
    assert_eq!(names(&modules), ["delay_8", "delay_twice_8"]);
    assert_eq!(delay_twice::circuit::<8>().name, "delay_twice");
    assert_equivalent(&delay_twice::circuit::<8>(), &modules);
}

#[derive(Domain)]
struct Eth;

#[koel::module]
fn two_domains(clk: Clock, eth: Clock<Eth>, a: Signal<1>, b: Signal<1, Eth>) -> Pair {
    Pair(delay(clk, a), delay(eth, b))
}

#[derive(Interface)]
struct Pair(Signal<1>, Signal<1, Eth>);

#[test]
fn domains_share_one_definition() {
    assert_eq!(names(&two_domains::modules()), ["delay_1", "two_domains"]);
}

#[derive(Interface)]
struct Lane {
    data: Signal<4>,
    valid: Signal<1>,
}

#[derive(Interface)]
struct Link {
    clk: Clock,
    lane: Lane,
}

#[koel::module]
fn stage(link: Link) -> (Lane, Signal<1>) {
    let spec = RegSpec::new(link.clk);
    let next = Lane {
        data: reg(&spec, link.lane.data),
        valid: reg(&spec, link.lane.valid),
    };
    let any = link.lane.data.ne(0);
    (next, any)
}

#[koel::module]
fn bare(lane: Lane) -> Lane {
    Lane {
        data: !lane.data,
        valid: lane.valid,
    }
}

#[koel::module]
fn chain(link: Link) -> (Lane, Signal<1>) {
    let clk = link.clk;
    let (lane, _) = stage(link);
    let (out, any) = stage(Link { clk, lane });
    let out = bare(out);
    (out, any)
}

#[test]
fn interfaces_cross_module_boundaries() {
    let modules = chain::modules();
    assert_eq!(names(&modules), ["stage", "bare", "chain"]);
    insta::assert_snapshot!(Verilog.transform(&modules[2]));
    assert_equivalent(&chain::circuit(), &modules);
    assert_lints(&modules);
}

#[koel::module]
fn checked(clk: Clock, a: Signal<4>) -> Signal<4> {
    let p = koel::formal::props(&RegSpec::new(clk));
    for i in 0..2 {
        p.assert("bit_clear", !a.bit(i));
    }
    a
}

#[koel::module]
fn checks(clk: Clock, a: Signal<4>) -> Signal<4> {
    checked(clk, a)
}

#[test]
fn repeated_property_names_in_a_submodule_are_allowed_as_when_inlined() {
    assert_eq!(names(&checks::modules()), ["checked", "checks"]);
}

#[koel::module]
fn pass(a: Signal<1>) -> Signal<1> {
    !a
}

#[koel::module]
fn looped(a: Signal<1>) -> Signal<1> {
    let w = Wire::<1>::new();
    let y = pass(w.q());
    w.assign(y & a);
    y
}

#[test]
#[should_panic(expected = "combinational loop")]
fn loop_through_a_submodule_is_rejected() {
    looped::modules();
}

#[koel::module]
fn two_paths(a: Signal<1>, b: Signal<1>) -> (Signal<1>, Signal<1>) {
    let na = !a;
    let nb = !b;
    (na, nb)
}

/// The loop runs through an output the top never uses, so the flat circuit drops it.
#[koel::module]
fn unread_loop(b: Signal<1>) -> Signal<1> {
    let w = Wire::<1>::new();
    let (na, nb) = two_paths(w.q(), b);
    w.assign(na);
    nb
}

#[test]
#[should_panic(expected = "combinational loop")]
fn loop_through_an_unread_output_is_rejected() {
    unread_loop::modules();
}

#[koel::module]
fn probed(a: Signal<4>) -> Signal<4> {
    let en: Signal<1> = input("en");
    output("debug", !a);
    mux(en, a, 0)
}

#[koel::module]
fn probed_mid(a: Signal<4>) -> Signal<4> {
    probed(a) + 1
}

#[koel::module]
fn probed_top(a: Signal<4>) -> Signal<4> {
    probed_mid(a)
}

/// `input()` and `output()` in a submodule reach the top, as they do when inlined.
#[test]
fn ports_declared_in_a_submodule_reach_the_top() {
    let modules = probed_top::modules();
    assert_equivalent(&probed_top::circuit(), &modules);
    assert_lints(&modules);
}

#[derive(Interface)]
struct Reply {
    lane: Lane,
    ready: Signal<1, Eth>,
}

#[koel::module]
fn replier(clk: Clock, a: Signal<4>, up: Signal<1, Eth>) -> Reply {
    let data = reg(&RegSpec::new(clk), a);
    Reply {
        lane: Lane {
            data,
            valid: a.ne(0),
        },
        ready: up,
    }
}

/// `valid` depends on `data` without a register: a path through two fields is no loop.
#[koel::module]
fn requester(clk: Clock, eth: Clock<Eth>, reply: Reply) -> (Signal<4>, Signal<1, Eth>) {
    let request = reply.lane.data + 1;
    let seen = reg(&RegSpec::new(eth), reply.ready);
    let _count = reg(&RegSpec::new(clk), request).enable(reply.lane.valid);
    (request, seen)
}

#[koel::module]
fn feedback(
    clk: Clock,
    eth: Clock<Eth>,
    up: Signal<1, Eth>,
) -> (Signal<4>, Signal<1>, Signal<1, Eth>) {
    let wires = Wires::<Reply>::new();
    let (request, seen) = requester(clk, eth, wires.q());
    let valid = wires.q().lane.valid;
    wires.assign(replier(clk, request, up));
    (request, valid, seen)
}

#[test]
fn wires_connect_modules_that_feed_each_other() {
    let modules = feedback::modules();
    assert_eq!(names(&modules), ["requester", "replier", "feedback"]);
    assert_equivalent(&feedback::circuit(), &modules);
    assert_lints(&modules);
}

#[test]
#[should_panic(expected = "wire `lane_data` declared but never assigned")]
fn unassigned_wires_are_rejected() {
    Circuit::build("t", || {
        let _ = Wires::<Reply>::new();
    });
}

/// `data` depends on itself through `bare`.
#[koel::module]
fn looped_field() -> Lane {
    let wires = Wires::<Lane>::new();
    let lane = wires.q();
    let inverted = bare(wires.q());
    wires.assign(inverted);
    lane
}

#[test]
#[should_panic(expected = "combinational loop: `data`")]
fn loop_through_one_field_is_rejected() {
    looped_field::circuit();
}

#[test]
#[should_panic(expected = "combinational loop")]
fn loop_through_one_field_and_a_submodule_is_rejected() {
    looped_field::modules();
}
