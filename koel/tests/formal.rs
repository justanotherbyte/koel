//! btor2 lowering and formal checks.

#[path = "../examples/counter.rs"]
mod counter_ex;
#[path = "../examples/fifo.rs"]
mod fifo_ex;
#[path = "../examples/fsm.rs"]
mod fsm_ex;
#[path = "../examples/memory.rs"]
mod memory_ex;
#[path = "../examples/sram.rs"]
mod sram_ex;

use std::process::Command;

use koel::Circuit;
use koel::formal::{Formal, KInduction, Mode, Ric3, Verdict, btor2, props};
use koel::prelude::*;

/// Parse and randomly simulate the model with `btorsim` if it is installed.
fn btorsim(model: &btor2::Btor2) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("model.btor2");
    std::fs::write(&file, &model.text).unwrap();
    match Command::new("btorsim")
        .args(["-r", "5"])
        .arg(&file)
        .output()
    {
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

/// Check `c` with rIC3, or `None` when rIC3 is not installed.
fn ric3(c: &Circuit, mode: Mode) -> Option<Vec<Verdict>> {
    match koel::formal::check::<Ric3>(c, &mode) {
        Err(e) if e.to_string().contains("not found on PATH") => {
            eprintln!("rIC3 not found, skipping");
            None
        }
        r => Some(r.unwrap_or_else(|e| panic!("{e}"))),
    }
}

/// The example counter with an assert, an assume and a cover added.
fn counter_with(limit: u64, assume_idle: bool) -> Circuit {
    Circuit::build("counter", || {
        let (clk, rst): (Clock, Reset) = (input("clk"), input("rst"));
        let en: Signal<1> = input("en");
        let spec = RegSpec::new(clk).reset(rst);
        let count = counter_ex::counter(clk, rst, en);
        let p = koel::formal::props(&spec);
        p.assert("below", count.le(limit));
        if assume_idle {
            p.assume("idle", !en);
        }
        p.cover("five", count.eq(5));
        output("count", count);
    })
}

#[test]
fn failing_assert_gives_a_trace() {
    let Some(v) = ric3(&counter_with(199, false), Mode::Bmc { depth: 250 }) else {
        return;
    };
    let [Verdict::Fails { property, trace }] = &v[..] else {
        panic!("{v:?}")
    };
    assert_eq!(property, "below");
    // 200 enabled edges out of reset, then the failing cycle.
    assert_eq!(trace.cycles.len(), 201);
    assert!(
        trace
            .cycles
            .iter()
            .take(200)
            .all(|c| c["en"] == 1 && c["rst"] == 0)
    );
}

#[test]
fn true_assert_is_proven() {
    let Some(v) = ric3(&counter_with(255, false), Mode::Prove) else {
        return;
    };
    assert!(matches!(v[..], [Verdict::Proven]), "{v:?}");
}

#[test]
fn bmc_pass_is_bounded() {
    let Some(v) = ric3(&counter_with(199, false), Mode::Bmc { depth: 20 }) else {
        return;
    };
    assert!(matches!(v[..], [Verdict::HoldsTo(20)]), "{v:?}");
}

#[test]
fn bmc_with_nothing_to_check_is_bounded() {
    let c = Circuit::build("cover_only", || {
        let spec: RegSpec = RegSpec::new(input("clk"));
        props(&spec).cover("any", input("a"));
    });
    let Some(v) = ric3(&c, Mode::Bmc { depth: 4 }) else {
        return;
    };
    assert!(matches!(v[..], [Verdict::HoldsTo(4)]), "{v:?}");
}

#[test]
fn covers_reached_or_bounded() {
    let Some(v) = ric3(&counter_with(255, false), Mode::Cover { depth: 10 }) else {
        return;
    };
    let [Verdict::Reached { property, trace }] = &v[..] else {
        panic!("{v:?}")
    };
    assert_eq!((property.as_str(), trace.cycles.len()), ("five", 6));
    let v = ric3(&counter_with(255, true), Mode::Cover { depth: 10 }).unwrap();
    assert!(matches!(v[..], [Verdict::HoldsTo(10)]), "{v:?}");
}

/// Prove each lowered op against what its doc says.
#[test]
fn ops_match_their_docs() {
    let dir = tempfile::tempdir().unwrap();
    let hex = dir.path().join("rom.hex");
    std::fs::write(&hex, "11 22 // two words\n@3 44\n").unwrap();
    let c = Circuit::build("ops", || {
        let spec: RegSpec = RegSpec::new(input("clk"));
        let p = koel::formal::props(&spec);
        let a: Signal<8> = input("a");
        let big: Signal<4> = input("big");
        let i: Signal<3> = input("i");
        let n: Signal<2> = input("n");
        p.assert("bit_past_top", big.lt(8) | !a.bit(big));
        p.assert("bit_in_range", i.ne(5) | a.bit(i).eq(a.bits::<1>(5, 5)));
        p.assert("shr_all", (a >> 9).eq(0));
        p.assert("shl", (a << 3).bits::<3>(2, 0).eq(0));
        p.assert(
            "sext",
            a.sext::<12>()
                .bits::<4>(11, 8)
                .eq(mux(a.bit(7), constant(15), constant(0))),
        );
        p.assert("lt", a.lt(a).eq(0));
        let rom = Mem::<8, 2>::rom(&hex);
        p.assert("rom0", rom.read(constant(0)).eq(0x11));
        p.assert("rom3", rom.read(constant(3)).eq(0x44));
        p.cover("rom2_free", rom.read(n).eq(0x99) & n.eq(2));
    });
    let Some(v) = ric3(&c, Mode::Prove) else {
        return;
    };
    assert!(matches!(v[..], [Verdict::Proven]), "{v:?}");
    let v = ric3(&c, Mode::Cover { depth: 1 }).unwrap();
    assert!(matches!(v[..], [Verdict::Reached { .. }]), "{v:?}");
}

#[test]
fn fifo_simulates() {
    fifo_ex::check();
}

// Form A: the module's own properties, every input free, its assumes applied.
#[koel::formal(fifo_ex::fifo::<8>, prove)]
fn fifo_proves() {}

#[koel::formal(fifo_ex::fifo::<8>, cover = 6, checker = Ric3)]
fn fifo_fills_up() {}

// Form B: a harness. The FIFO's own assumes become asserts here, so the
// harness has to keep its side of the contract.
#[koel::formal(prove)]
fn fifo_in_a_harness(f: &mut Formal<Ric3>) {
    let push: Signal<1> = f.any();
    let pop: Signal<1> = f.any();
    let q = fifo_ex::fifo::<8>(f.clock(), f.reset(), push, pop, f.any());
    let p = props(&f.spec());
    p.assume("push_only_with_room", !(q.full & push));
    p.assume("pop_only_with_data", !(q.empty & pop));
    p.assert("full_is_four", q.full == (q.count == 4));
}

#[koel::formal(bmc = 10)]
#[should_panic(expected = "`no_pop_when_empty` fails after 1 cycles; counterexample in sim_build")]
fn fifo_contract_checked_in_a_harness(f: &mut Formal<Ric3>) {
    let q = fifo_ex::fifo::<8>(f.clock(), f.reset(), f.any(), f.any(), f.any());
    let p = props(&f.spec());
    p.assume("push_only_with_room", !q.full);
}

#[derive(Interface)]
struct CountIn {
    clk: Clock,
    en: Signal<1>,
    step: Signal<4>,
}

#[koel::module]
fn count_by(rst: Reset, i: CountIn) -> Signal<8> {
    let spec = RegSpec::new(i.clk).reset(rst);
    reg_fb(&spec, |q: Signal<8>| q + i.step.zext()).enable(i.en)
}

#[koel::formal(prove)]
fn any_struct_with_overrides(f: &mut Formal<Ric3>) {
    let i = CountIn {
        clk: f.clock(),
        step: constant(2),
        ..f.any_struct()
    };
    let count = count_by(f.reset(), i);
    props(&f.spec()).assert("even", !count.bit(0));
}

#[test]
fn any_struct_names_inputs_after_fields() {
    let c = Circuit::build("t", || {
        let mut f = Formal::<Ric3>::new();
        let _: Signal<1> = f.any();
        let i: CountIn = f.any_struct();
        props(&f.spec()).assert("p", i.en | i.step.eq(0));
    });
    let inputs = btor2::emit(&c).inputs;
    let names: Vec<_> = inputs.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(
        names,
        ["rst", "any_1", "any_2_clk", "any_2_en", "any_2_step"]
    );
}

#[test]
#[should_panic(expected = "formal checks support one clock, `t` has 2: clk, any_1_clk")]
fn any_struct_clock_must_be_overridden() {
    let c = Circuit::build("t", || {
        let mut f = Formal::<Ric3>::new();
        let i: CountIn = f.any_struct();
        let count = count_by(f.reset(), i);
        props(&f.spec()).assert("p", count.ne(9));
    });
    btor2::emit(&c);
}

#[test]
#[should_panic(expected = "formal checks can't model inout port `any_1_pad` in `t`")]
fn any_struct_rejects_inout() {
    #[derive(Interface)]
    struct Pad {
        pad: Inout,
    }
    let c = Circuit::build("t", || {
        let mut f = Formal::<Ric3>::new();
        let i: Pad = f.any_struct();
        props(&f.spec()).assert("p", i.pad.q());
    });
    btor2::emit(&c);
}

#[koel::formal(prove)]
fn counter_in_a_harness(f: &mut Formal<Ric3>) {
    let limit: Signal<8> = f.any_const();
    let count = counter_ex::counter(f.clock(), f.reset(), f.any());
    let p = props(&f.spec());
    p.assume("limit_small", limit.lt(100));
    p.cover("passes_limit", count.gt(limit));
    p.assert("byte", count.le(255));
}

#[koel::formal(cover = 120)]
fn counter_covers_in_a_harness(f: &mut Formal<Ric3>) {
    let limit: Signal<8> = f.any_const();
    let count = counter_ex::counter(f.clock(), f.reset(), f.any());
    let p = props(&f.spec());
    p.assume("limit_small", limit.lt(100));
    p.cover("passes_limit", count.gt(limit) & limit.gt(90));
}

#[test]
fn trace_replays_in_simulation() {
    let c = counter_with(199, false);
    let Some(v) = ric3(&c, Mode::Bmc { depth: 250 }) else {
        return;
    };
    let [Verdict::Fails { trace, .. }] = &v[..] else {
        panic!("{v:?}")
    };
    let dir = tempfile::tempdir().unwrap();
    let vcd = dir.path().join("cex.vcd");
    let mut dut = trace.replay::<Icarus>(&c, &vcd).unwrap();
    assert_eq!(dut.get("count"), 200);
    drop(dut);
    assert!(
        std::fs::read_to_string(&vcd)
            .unwrap()
            .contains("$enddefinitions")
    );
}

// Each assert fails on one input value; replaying it checks that simulation of
// the Verilog computes the same as the btor2 model.
#[koel::formal(bmc = 2)]
#[should_panic(expected = "`wide_index` fails after 1 cycles; counterexample in")]
fn replay_agrees_on_bit_select(f: &mut Formal<Ric3>) {
    let (a, big): (Signal<8>, Signal<4>) = (f.any(), f.any());
    props(&f.spec()).assert("wide_index", !(a.bit(big) & big.gt(5)));
}

#[koel::formal(bmc = 2)]
#[should_panic(expected = "`sign` fails after 1 cycles; counterexample in")]
fn replay_agrees_on_sext_and_shift(f: &mut Formal<Ric3>) {
    let a: Signal<8> = f.any();
    let x = (a.sext::<12>() >> 2) ^ (a << 1).zext::<12>();
    props(&f.spec()).assert("sign", x.ne(0x3c2));
}

#[koel::formal(bmc = 3)]
#[should_panic(expected = "may need the start values the checker picked")]
fn replay_cannot_set_start_values(f: &mut Formal<Ric3>) {
    let k: Signal<8> = f.any_const();
    props(&f.spec()).assert("not_77", k.ne(77));
}

#[koel::formal(prove)]
fn counter_steps_by_one(f: &mut Formal<Ric3>) {
    use koel::formal::{changed, fell, implies, past, past_valid, rose, stable};
    let spec = f.spec();
    let en: Signal<1> = f.any();
    let count = counter_ex::counter(f.clock(), f.reset(), en);
    let counted = past_valid(&spec) & past(&spec, en) & !past(&spec, f.reset());
    let held = past_valid(&spec) & !past(&spec, en) & !past(&spec, f.reset());
    let p = props(&spec);
    p.assert("steps", implies(counted, count.eq(past(&spec, count) + 1)));
    p.assert("holds", implies(held, stable(&spec, count)));
    p.assert("moves", implies(counted, changed(&spec, count)));
    let bit0 = count.bit(0);
    p.assert(
        "rose_or_fell",
        implies(counted, rose(&spec, bit0) | fell(&spec, bit0)),
    );
}

#[koel::formal(bmc = 5)]
#[should_panic(expected = "`steps` fails")]
fn past_without_past_valid_fails(f: &mut Formal<Ric3>) {
    use koel::formal::past;
    let spec = f.spec();
    let count = counter_ex::counter(f.clock(), f.reset(), koel::constant(1));
    props(&spec).assert("steps", count.eq(past(&spec, count) + 1));
}

#[koel::formal(prove)]
fn operators_in_a_harness(f: &mut Formal<Ric3>) {
    let (a, b): (Signal<4>, Signal<4>) = (f.any(), f.any());
    let p = props(&f.spec());
    for k in 0..2 {
        // `k < 1` stays a Rust bool.
        let x = if k < 1 { a } else { b };
        p.assert(&format!("literal_{k}"), (x < 3) == x.lt(3));
    }
    p.assert("eq", (a == b).eq(a.eq(b)));
    p.assert("ne", (a != b).eq(a.ne(b)));
    p.assert("lt", (a < b).eq(a.lt(b)));
    p.assert("le", (a <= b).eq(a.le(b)));
    p.assert("gt", (a > b).eq(a.gt(b)));
    p.assert("ge", (a >= b).eq(a.ge(b)));
}

/// `level` and `was_enabled` are registers that the module doesn't return.
#[koel::module]
fn divider(clk: Clock, rst: Reset, en: Signal<1>) -> Signal<1> {
    let spec = RegSpec::new(clk).reset(rst);
    let level = reg_fb(&spec, |q: Signal<4>| mux(q.eq(9), 0, q + 1)).enable(en);
    level.eq(9) & reg(&spec, en).named("was_enabled")
}

// ANCHOR: peek
#[koel::formal(prove)]
fn divider_counts_enables(f: &mut Formal<Ric3>) {
    let en = f.any();
    divider(f.clock(), f.reset(), en);
    let level = f.peek::<4>("level");
    let model = reg_fb(&f.spec(), |q: Signal<4>| mux(q.eq(9), 0, q + 1)).enable(en);
    props(&f.spec()).assert("level_matches", level.eq(model));
}
// ANCHOR_END: peek

/// Build a harness without running a checker.
fn elaborate(body: impl FnOnce(&mut Formal<Ric3>)) -> Circuit {
    Circuit::build("harness", || body(&mut Formal::new()))
}

#[test]
fn peek_finds_the_named_register() {
    let c = elaborate(|f| {
        let q = divider(f.clock(), f.reset(), f.any());
        output("q", q);
        // The same name on the same signal is still one match.
        f.peek::<4>("level").named("level");
        output("level_out", f.peek::<4>("level"));
        output("was_enabled_out", f.peek::<1>("was_enabled"));
    });
    let v = koel::hdl::verilog::emit(&c);
    assert!(v.contains("assign level_out = level;"), "{v}");
    assert!(v.contains("assign was_enabled_out = was_enabled;"), "{v}");
}

#[test]
#[should_panic(expected = "koel: no signal named `lvl` so far in `harness`")]
fn peek_rejects_a_missing_name() {
    elaborate(|f| {
        divider(f.clock(), f.reset(), f.any());
        f.peek::<4>("lvl");
    });
}

#[test]
#[should_panic(expected = "koel: `level` is 4 bits, but `peek` asked for 5")]
fn peek_rejects_a_wrong_width() {
    elaborate(|f| {
        divider(f.clock(), f.reset(), f.any());
        f.peek::<5>("level");
    });
}

#[test]
#[should_panic(expected = "koel: more than one signal is named `level` in `harness`")]
fn peek_rejects_two_instances() {
    elaborate(|f| {
        divider(f.clock(), f.reset(), f.any());
        divider(f.clock(), f.reset(), f.any());
        f.peek::<4>("level");
    });
}

/// The second `both` is the same node as `first`, so no node in the circuit shows its name.
#[test]
#[should_panic(expected = "koel: more than one signal is named `both`")]
fn peek_rejects_a_name_hidden_by_sharing() {
    #[koel::module]
    fn inner(a: Signal<1>, b: Signal<1>) -> Signal<1> {
        let both = a & b;
        both
    }
    elaborate(|f| {
        let (a, b, c) = (f.any(), f.any(), f.any());
        (a & b).named("first");
        inner(a, c);
        inner(a, b);
        f.peek::<1>("both");
    });
}

/// Counts 0 to 9 and wraps, but only when a free enable is high.
fn digit(f: &mut Formal<KInduction>) -> Signal<4> {
    let en: Signal<1> = f.any();
    reg_fb(&f.spec(), |q: Signal<4>| {
        mux(en, mux(q.eq(9), constant(0), q + 1), q)
    })
}

#[koel::formal(fifo_ex::fifo::<8>, prove, checker = KInduction)]
fn fifo_proves_by_induction() {}

// True, but 11 steps to 12 and the enable can hold 11 for any number of cycles.
#[koel::formal(prove)]
#[should_panic(expected = "not inductive within 20 cycles, but none fails in the first 20 cycles")]
fn unreachable_state_is_not_inductive(f: &mut Formal<KInduction>) {
    let n = digit(f);
    props(&f.spec()).assert("not_twelve", n.ne(12));
}

#[koel::formal(prove)]
fn stronger_assert_makes_it_inductive(f: &mut Formal<KInduction>) {
    let n = digit(f);
    let p = props(&f.spec());
    p.assert("inv_digit", n.le(9));
    p.assert("not_twelve", n.ne(12));
}

#[koel::formal(prove)]
#[should_panic(expected = "`not_five` fails after 6 cycles; counterexample in")]
fn induction_gives_a_counterexample(f: &mut Formal<KInduction>) {
    let n = digit(f);
    props(&f.spec()).assert("not_five", n.ne(5));
}

// Nothing to check counts as proven, as it does with `Ric3`.
#[koel::formal(prove)]
fn induction_with_nothing_to_check(f: &mut Formal<KInduction>) {
    let n = digit(f);
    props(&f.spec()).cover("nine", n.eq(9));
}

#[test]
fn checker_crash_is_an_error() {
    use koel::formal::Checker;
    let dir = tempfile::tempdir().unwrap();
    let model = dir.path().join("model.btor2");
    std::fs::write(&model, "not btor2\n").unwrap();
    let err = KInduction::run(&model, &Mode::Prove).unwrap_err();
    assert!(err.to_string().contains("`rIC3` failed"), "{err}");
}

/// Whether a register reads 3 on every cycle its reset is high.
fn shows_reset_at_once(spec: impl FnOnce(RegSpec, Reset) -> RegSpec) -> Option<Vec<Verdict>> {
    let c = Circuit::build("t", || {
        let (free, rst) = (RegSpec::new(input("clk")), input("rst"));
        let d: Signal<4> = input("d");
        let q = reg(&spec(free, rst), d).reset_to(3);
        props(&free).assert("at_once", koel::formal::implies(rst, q.eq(3)));
    });
    btorsim(&btor2::emit(&c));
    ric3(&c, Mode::Prove)
}

#[test]
fn async_reset_shows_on_the_same_cycle() {
    if let Some(v) = shows_reset_at_once(RegSpec::async_reset) {
        assert!(matches!(v[..], [Verdict::Proven]), "{v:?}");
    }
    if let Some(v) = shows_reset_at_once(RegSpec::reset) {
        assert!(matches!(v[..], [Verdict::Fails { .. }]), "{v:?}");
    }
}
