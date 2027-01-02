//! What `#[koel::formal]` tests run on.

use super::checker::{Checker, Mode, Verdict, check, cover_names};
use super::witness::Trace;
use crate::ir::{Op, PropertyKind, with_builder};
use crate::{Circuit, Clock, Icarus, Port, RegSpec, Reset, Signal, input, reg_fb};
use std::marker::PhantomData;
use std::path::PathBuf;

/// A formal harness: a clock, a reset and free inputs, checked with `C`.
///
/// `#[koel::formal(prove)] fn env(f: &mut Formal<Ric3>) { .. }` runs the body
/// inside [`Circuit::build`], then checks every property it made.
pub struct Formal<C> {
    clock: Clock,
    reset: Reset,
    next: usize,
    _c: PhantomData<fn() -> C>,
}

impl<C: Checker> Formal<C> {
    /// Inputs `clk` and `rst`. Call inside elaboration.
    #[doc(hidden)]
    pub fn new() -> Self {
        Formal {
            clock: input("clk"),
            reset: input("rst"),
            next: 0,
            _c: PhantomData,
        }
    }

    pub fn clock(&self) -> Clock {
        self.clock
    }

    /// Free, like every input: the checker may raise it on any cycle.
    pub fn reset(&self) -> Reset {
        self.reset
    }

    /// The harness clock and reset.
    pub fn spec(&self) -> RegSpec {
        RegSpec::new(self.clock).reset(self.reset)
    }

    /// A fresh input, `any_<n>`, free on every cycle.
    pub fn any<const W: usize>(&mut self) -> Signal<W> {
        self.any_struct()
    }

    /// A `#[derive(Interface)]` struct with a fresh input for each field, `any_<n>_<field>`.
    /// Override the fields that matter with `..f.any_struct()`.
    ///
    /// Set a clock field to [`clock`](Self::clock), because a model has one clock.
    /// A struct with an [`Inout`](crate::Inout) field can't be checked.
    pub fn any_struct<T: Port>(&mut self) -> T {
        self.next += 1;
        T::input(&format!("any_{}", self.next))
    }

    /// A value that is free but stays the same on every cycle, `any_const_<n>`.
    pub fn any_const<const W: usize>(&mut self) -> Signal<W> {
        self.next += 1;
        let q = reg_fb(&RegSpec::new(self.clock), |q: Signal<W>| q);
        q.named(&format!("any_const_{}", self.next))
    }

    /// The signal inside a design that a module's `let` or [`named`](Signal::named)
    /// called `name`. Call the module first. Panics if no signal has that name so far,
    /// if more than one does, or if its width isn't `W`.
    ///
    /// The result is in `Sys` even if the design put the signal in another domain.
    /// Formal checks reject a second clock, so every signal is sampled on this one.
    pub fn peek<const W: usize>(&self, name: &str) -> Signal<W> {
        with_builder(|b| {
            let found = b.find(name);
            let width = b.nodes[found.id.0].width;
            assert!(
                width == W,
                "koel: `{name}` is {width} bits, but `peek` asked for {W}"
            );
            Signal::from_raw(found)
        })
    }
}

/// `#[koel::formal]` with a harness: build it as circuit `name`, then [`run`].
#[doc(hidden)]
pub fn run_harness<C: Checker>(name: &str, mode: Mode, test: &str, body: fn(&mut Formal<C>)) {
    let circuit = Circuit::build(name, || body(&mut Formal::new()));
    run::<C>(&circuit, mode, test);
}

/// Check `circuit` and panic unless it passes: `Proven`, `HoldsTo` in BMC mode,
/// or every cover `Reached`.
#[doc(hidden)]
pub fn run<C: Checker>(circuit: &Circuit, mode: Mode, test: &str) {
    let verdicts = check::<C>(circuit, &mode).unwrap_or_else(|e| panic!("{e}"));
    let name = &circuit.name;
    if let Mode::Cover { depth } = mode {
        let missed: Vec<String> = cover_names(circuit)
            .into_iter()
            .zip(&verdicts)
            .filter_map(|(cover, v)| match v {
                Verdict::Reached { .. } => None,
                Verdict::Unknown(why) => Some(format!("`{cover}` ({why})")),
                _ => Some(format!("`{cover}`")),
            })
            .collect();
        assert!(
            missed.is_empty(),
            "koel: `{name}`: not reached within {depth} cycles: {}",
            missed.join(", ")
        );
        return;
    }
    match &verdicts[..] {
        [Verdict::Proven] => {}
        [Verdict::HoldsTo(n)] if matches!(mode, Mode::Bmc { .. }) => {
            eprintln!("koel: `{name}`: no failure within {n} cycles (bounded, not a proof)")
        }
        [Verdict::Fails { property, trace }] => {
            let vcd: PathBuf = ["sim_build"].into_iter().chain(test.split("::")).collect();
            let note = replay(circuit, property, trace, &vcd.join("counterexample.vcd"));
            panic!(
                "koel: `{name}`: `{property}` fails after {} cycles; {note}",
                trace.cycles.len()
            )
        }
        [Verdict::Unknown(why)] => panic!("koel: `{name}`: {} gave no answer: {why}", C::NAME),
        [Verdict::HoldsTo(n)] => panic!("koel: `{name}`: only checked to {n} cycles, not proven"),
        v => unreachable!("{v:?}"),
    }
}

/// Replay a failing trace on Icarus into `vcd` and check the assert's condition
/// is 0 there too. Says where the VCD is, or why the replay is not to be trusted.
fn replay(circuit: &Circuit, property: &str, trace: &Trace, vcd: &std::path::Path) -> String {
    let opened = std::fs::create_dir_all(vcd.parent().unwrap())
        .map_err(crate::sim::Error::from)
        .and_then(|()| trace.replay::<Icarus>(circuit, vcd));
    let mut dut = match opened {
        Ok(dut) => dut,
        Err(e) => return format!("no VCD: {e}"),
    };
    let cond = circuit
        .order
        .iter()
        .map(|&id| circuit.node(id))
        .find(|n| matches!(&n.op, Op::Property { kind: PropertyKind::Assert | PropertyKind::Assume, name, .. } if name == property))
        .map(|n| n.inputs[0])
        .expect("koel: failing property not in circuit");
    let got = dut.get(&circuit.names[cond.0]);
    let vcd = vcd.display();
    if got == 0 {
        format!("counterexample in {vcd}")
    } else if derived_reset(circuit) {
        format!(
            "the condition is {got} when replayed into {vcd}: a register's reset is not an \
             input, so replay may not have started it at its reset value"
        )
    } else if !trace.init.is_empty() {
        format!(
            "the condition is {got} when replayed into {vcd}: the failure may need the start \
             values the checker picked, which simulation can't set: {:?}",
            trace.init
        )
    } else {
        format!(
            "koel bug: the condition is {got} when replayed into {vcd}, so the btor2 \
             and Verilog emitters disagree"
        )
    }
}

/// Some register's reset is logic, not an input pin replay can raise.
fn derived_reset(circuit: &Circuit) -> bool {
    circuit.order.iter().any(|&id| {
        let f = circuit.node(id).facts();
        let derived = |r| !matches!(circuit.node(r).op, Op::Input(_));
        f.registered && f.reset.is_some_and(derived)
    })
}
