//! What `#[koel::formal]` tests run on.

use super::checker::{Checker, Mode, Verdict, check, cover_names};
use crate::{Circuit, Clock, RegSpec, Reset, Signal, input, reg_fb};
use std::marker::PhantomData;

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
        self.next += 1;
        input(&format!("any_{}", self.next))
    }

    /// A value that is free but stays the same on every cycle, `any_const_<n>`.
    pub fn any_const<const W: usize>(&mut self) -> Signal<W> {
        self.next += 1;
        let q = reg_fb(&RegSpec::new(self.clock), |q: Signal<W>| q);
        q.named(&format!("any_const_{}", self.next))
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
    let _ = test;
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
        [Verdict::HoldsTo(n)] => {
            eprintln!("koel: `{name}`: no failure within {n} cycles (bounded, not a proof)")
        }
        [Verdict::Fails { property, trace }] => panic!(
            "koel: `{name}`: `{property}` fails after {} cycles",
            trace.cycles.len()
        ),
        [Verdict::Unknown(why)] => panic!("koel: `{name}`: {} gave no answer: {why}", C::NAME),
        v => unreachable!("{v:?}"),
    }
}
