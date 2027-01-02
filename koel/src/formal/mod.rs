//! Formal verification: assertions, assumptions and cover points written in Rust.
//!
//! ```
//! use koel::prelude::*;
//! use koel::formal::props;
//!
//! #[koel::module]
//! fn counter(clk: Clock, rst: Reset) -> Signal<8> {
//!     let spec = RegSpec::new(clk).reset(rst);
//!     let count = reg_fb(&spec, |q: Signal<8>| mux(q.eq(9), constant(0), q + 1));
//!     props(&spec).assert("below_ten", count.lt(10));
//!     count
//! }
//! # counter::circuit();
//! ```
//!
//! A property is ignored on cycles where its spec's reset is high.

pub mod btor2;
mod checker;
mod harness;
mod ric3;
pub mod temporal;
pub mod witness;

pub use checker::{Checker, Mode, RawResult, Verdict, check, cover_names};
pub use harness::{Formal, run, run_harness};
pub use ric3::{KInduction, Ric3};
pub use temporal::{changed, fell, implies, past, past_valid, rose, stable};
pub use witness::Trace;

use crate::domain::Domain;
use crate::ir::{Op, PropertyKind, Raw, with_builder};
use crate::reg::RegSpec;
use crate::signal::Signal;
use std::marker::PhantomData;

/// Properties clocked by one [`RegSpec`]'s clock and gated by its reset.
#[derive(Debug)]
pub struct Props<D> {
    clock: Raw,
    reset: Option<Raw>,
    _d: PhantomData<fn() -> D>,
}

impl<D> Clone for Props<D> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<D> Copy for Props<D> {}

/// Properties on `spec`'s clock, ignored while its reset is high.
///
/// The condition must be in the spec's domain.
/// ```compile_fail,E0308
/// use koel::prelude::*;
/// #[derive(Domain)]
/// struct Eth;
/// let clk: Clock<Eth> = input("clk");
/// let ok: Signal<1> = input("ok");
/// koel::formal::props(&RegSpec::new(clk)).assert("ok", ok);
/// ```
pub fn props<D: Domain>(spec: &RegSpec<D>) -> Props<D> {
    let (clock, reset) = spec.parts();
    Props {
        clock,
        reset,
        _d: PhantomData,
    }
}

impl<D: Domain> Props<D> {
    /// `cond` holds on every cycle out of reset.
    pub fn assert(&self, name: &str, cond: Signal<1, D>) {
        self.push(PropertyKind::Assert, name, cond)
    }

    /// Only consider runs where `cond` holds on every cycle out of reset. Inside a
    /// module called from another one, this is checked as an assertion instead.
    pub fn assume(&self, name: &str, cond: Signal<1, D>) {
        self.push(PropertyKind::Assume, name, cond)
    }

    /// Some run reaches a cycle out of reset where `cond` holds.
    pub fn cover(&self, name: &str, cond: Signal<1, D>) {
        self.push(PropertyKind::Cover, name, cond)
    }

    fn push(&self, kind: PropertyKind, name: &str, cond: Signal<1, D>) {
        with_builder(|b| {
            let op = Op::Property {
                kind,
                name: name.into(),
                clock: b.own(self.clock),
                reset: self.reset.map(|r| b.own(r)),
                depth: b.depth,
            };
            b.push(op, &[cond.0], 0);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::props;
    use crate::ir::{Op, PropertyKind};
    use crate::prelude::*;

    fn properties(c: &Circuit) -> Vec<(String, usize)> {
        c.order
            .iter()
            .filter_map(|&id| match &c.node(id).op {
                Op::Property { name, depth, .. } => Some((name.clone(), *depth)),
                _ => None,
            })
            .collect()
    }

    #[crate::module]
    fn inner(clk: Clock, a: Signal<1>) -> Signal<1> {
        props(&RegSpec::new(clk)).assume("inner_a", a);
        !a
    }

    #[crate::module]
    fn outer(clk: Clock, a: Signal<1>) -> Signal<1> {
        props(&RegSpec::new(clk)).assert("outer_a", a);
        inner(clk, a)
    }

    #[test]
    fn properties_survive_dce_and_are_not_deduplicated() {
        let c = Circuit::build("t", || {
            let spec = RegSpec::new(input("clk")).reset(input("rst"));
            let a: Signal<1> = input("a");
            props(&spec).assert("x", a);
            props(&spec).assert("y", a);
            props(&spec).cover("z", a);
        });
        let names: Vec<_> = properties(&c).into_iter().map(|(n, _)| n).collect();
        assert_eq!(names, ["x", "y", "z"]);
    }

    /// `step` drives the clocks in the Verilog, so extern clocks count and property clocks don't.
    #[test]
    fn simulator_clocks_leave_out_properties() {
        let c = Circuit::build("t", || {
            let [reg_clk, ext_clk, prop_clk]: [Clock; 3] =
                ["reg_clk", "ext_clk", "prop_clk"].map(input);
            let d: Signal<1> = input("d");
            output("q", reg(&RegSpec::new(reg_clk), d));
            let ins = [("clk", crate::__private::raw(ext_clk)), ("d", d.0)];
            crate::__private::instance("m", &[], &[], 1, &ins, &[]);
            props(&RegSpec::new(prop_clk)).assert("p", d);
        });
        let index = crate::sim::Index::new(&c);
        let names = index
            .clocks
            .iter()
            .map(|&i| &index.signals[i as usize].name);
        let mut names: Vec<_> = names.collect();
        names.sort();
        assert_eq!(names, ["ext_clk", "reg_clk"]);
    }

    #[test]
    #[should_panic(expected = "one clock, `t` has 2")]
    fn formal_clocks_include_properties() {
        let c = Circuit::build("t", || {
            let d: Signal<1> = input("d");
            output("q", reg(&RegSpec::new(input("reg_clk")), d));
            props(&RegSpec::new(input("prop_clk"))).assert("p", d);
        });
        super::btor2::emit(&c);
    }

    #[test]
    fn verilog_skips_properties() {
        let build = |with: bool| {
            Circuit::build("t", || {
                let spec = RegSpec::new(input("clk"));
                let q = reg_fb(&spec, |q: Signal<4>| q + 1);
                if with {
                    props(&spec).assert("small", q.lt(9));
                }
                output("q", q);
            })
        };
        // The condition's logic stays, unused; the property itself leaves no trace.
        let [a, b] = [false, true].map(|w| crate::hdl::verilog::emit(&build(w)));
        assert!(
            a.lines().all(|l| b.contains(l)) && !b.contains("small"),
            "{b}"
        );
    }

    #[test]
    #[should_panic(expected = "koel: duplicate property name `p`")]
    fn duplicate_property_names_rejected() {
        Circuit::build("t", || {
            let spec: RegSpec = RegSpec::new(input("clk"));
            props(&spec).assert("p", input("a"));
            props(&spec).cover("p", input("b"));
        });
    }

    #[test]
    fn module_called_twice_gets_suffixed_property_names() {
        let c = Circuit::build("h", || {
            let clk: Clock = input("clk");
            output("x", outer(clk, input("a")));
            output("y", outer(clk, input("b")));
        });
        let mut names: Vec<_> = properties(&c).into_iter().map(|(n, _)| n).collect();
        names.sort();
        assert_eq!(names, ["inner_a", "inner_a_1", "outer_a", "outer_a_1"]);
    }

    #[test]
    fn nesting_depth_recorded() {
        let expect = |d: usize| vec![("outer_a".to_string(), d), ("inner_a".to_string(), d + 1)];
        let mut got = properties(&outer::circuit());
        got.sort_by_key(|p| p.1);
        assert_eq!(got, expect(0));
        // Called from a harness, the module itself is nested.
        let c = Circuit::build("h", || {
            output("o", outer(input("clk"), input("a")));
        });
        let mut got = properties(&c);
        got.sort_by_key(|p| p.1);
        assert_eq!(got, expect(1));
        assert!(c.order.iter().any(|&id| matches!(
            c.node(id).op,
            Op::Property {
                kind: PropertyKind::Assume,
                ..
            }
        )));
    }
}
