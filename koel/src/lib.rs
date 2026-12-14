//! koel: a Rust eDSL for hardware design.
//!
//! Rust functions on [`Signal`]s build a circuit graph when they run. The
//! graph is checked, then printed as Verilog or simulated.
//!
//! `#[koel::module]` on `fn adder` adds an empty `struct adder {}` whose
//! `adder::circuit()` which elaborates the function into a [`Circuit`]. Calling
//! `adder(..)` inside another module inlines it.
//!
//! ```
//! use koel::prelude::*;
//!
//! #[koel::module]
//! fn adder(a: Signal<4>, b: Signal<4>) -> (Signal<4>, Signal<1>) {
//!     let wide = a.zext::<5>() + b.zext::<5>();
//!     let sum = wide.bits::<4>(3, 0);
//!     let carry = wide.bit(4);
//!     (sum, carry)
//! }
//!
//! let c = adder::circuit();
//! assert!(c.to_verilog().starts_with("module adder ("));
//!
//! let mut dut = Dut::new(&c);
//! dut.set("a", 9);
//! dut.set("b", 8);
//! dut.eval();
//! assert_eq!((dut.get("sum"), dut.get("carry")), (1, 1));
//! ```
//!
//! Without the macro, use [`Circuit::build`] with [`input`] and [`output`].
//! Elaboration errors (width mismatch, unassigned register, combinational
//! loop, signal used outside elaboration) panic with a `koel:` message.

extern crate self as koel;

mod bundle;
mod circuit;
mod domain;
pub mod hdl;
pub mod ir;
mod mem;
mod reg;
mod signal;
mod sim;
mod verilog;

pub use circuit::Circuit;
pub use bundle::{Bundle, Stream, mux};
pub use domain::{Async, Domain, Sys, assume_domain, sync2};
pub use koel_macros::{Bundle, Domain, module};
pub use mem::{Mem, MemReader};
pub use reg::{Clock, Reg, RegSpec, Reset, Wire, reg, reg_fb};
pub use sim::Dut;
pub use signal::{Port, Signal, constant, input, output};

/// `dut!(name = path::to::module);` elaborates the module and binds `let mut name = Dut::new(&circuit)`.
/// Generic modules take their arguments after the path: `dut!(name = adder::<4>);`.
/// The binding name is an argument because `macro_rules!` hygiene hides names it invents.
#[macro_export]
macro_rules! dut {
    ($name:ident = $($m:ident)::+ $(::<$($g:tt),+>)?) => {
        let __koel_circuit = $($m)::+::circuit$(::<$($g),+>)?();
        let mut $name = $crate::Dut::new(&__koel_circuit);
    };
}

#[doc(hidden)]
pub mod __private {
    use crate::Signal;

    /// `Named(x).__koel_name(n)` names `x` if it is a `Signal`, else returns it untouched.
    /// The inherent method wins over the `NameAny` trait method when it applies.
    pub struct Named<T>(pub T);

    impl<const W: usize, D> Named<Signal<W, D>> {
        pub fn __koel_name(self, name: &str) -> Signal<W, D> {
            self.0.name_if_unnamed(name)
        }
    }

    pub trait NameAny {
        type Out;
        fn __koel_name(self, name: &str) -> Self::Out;
    }

    impl<T> NameAny for Named<T> {
        type Out = T;
        fn __koel_name(self, _: &str) -> T {
            self.0
        }
    }
}

pub mod prelude {
    pub use crate::{
        Async, Bundle, Circuit, Clock, Domain, Dut, Mem, MemReader, Reg, RegSpec, Reset, Signal, Stream, Sys, Wire, constant, dut,
        input, mux, output, reg, reg_fb, sync2,
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use ir::{Op, with_builder};

    #[test]
    fn hash_consing_dedups_identical_nodes() {
        let c = Circuit::build("t", || {
            with_builder(|b| {
                let a = b.push(Op::Input("a".into()), &[], 4);
                let x = b.push(Op::Add, &[a, a], 4);
                let y = b.push(Op::Add, &[a, a], 4);
                assert_eq!(x.id, y.id);
            })
        });
        assert_eq!(c.nodes.len(), 2);
    }

    #[test]
    fn signal_ops_build_expected_nodes() {
        let c = Circuit::build("t", || {
            let a: Signal<4> = input("a");
            let b: Signal<4> = input("b");
            let s = (a + b).named("s");
            let wide = a.zext::<6>().concat::<2, 8>(s.bits::<2>(1, 0));
            output("o", mux(s.lt(b), wide, constant(3)));
            output("n", !(a & b | a ^ (b - a)));
            output("e", a.eq(b) & a.bit(3));
            output("x", b.sext::<8>());
        });
        assert_eq!(c.nodes[2].name.as_deref(), Some("s"));
        assert!(c.nodes.iter().any(|n| n.op == Op::Select { hi: 1, lo: 0 } && n.width == 2));
        assert!(c.nodes.iter().any(|n| n.op == Op::Concat && n.width == 8));
    }

    #[test]
    #[should_panic(expected = "width mismatch")]
    fn bad_bits_width_rejected() {
        Circuit::build("t", || {
            let a: Signal<4> = input("a");
            a.bits::<3>(3, 0);
        });
    }

    #[test]
    #[should_panic(expected = "outside module elaboration")]
    fn signal_outside_module_panics() {
        let _: Signal<4> = constant(1);
    }

    #[test]
    #[should_panic(expected = "different circuit")]
    fn signal_from_other_circuit_panics() {
        let mut leaked = None;
        Circuit::build("outer", || {
            leaked = Some(input::<Signal<4>>("a"));
            Circuit::build("inner", || {
                let _ = leaked.unwrap() + leaked.unwrap();
            });
        });
    }

    #[test]
    fn registers_record_spec() {
        let c = Circuit::build("t", || {
            let spec = RegSpec::new(input("clk")).reset(input("rst"));
            let en: Signal<1> = input("en");
            let cnt = reg_fb(&spec, |q: Signal<8>| q + constant(1)).enable(en).reset_to(7);
            let r = Reg::<8>::new(&spec);
            let q = r.q();
            r.assign(cnt);
            output("o", reg(&spec, q));
        });
        let regs: Vec<_> = c.nodes.iter().filter(|n| matches!(n.op, Op::Reg { .. })).collect();
        assert_eq!(regs.len(), 3);
        assert!(matches!(regs[0].op, Op::Reg { reset_value: 7, enable: Some(_), reset: Some(_), .. }));
        assert!(regs.iter().all(|r| r.inputs.len() == 1));
    }

    #[test]
    #[should_panic(expected = "register #1 (Reg")]
    fn unassigned_register_rejected() {
        Circuit::build("t", || {
            let spec = RegSpec::new(input("clk"));
            let r = Reg::<4>::new(&spec);
            output("o", r.q());
            drop(r);
        });
    }

    #[test]
    #[should_panic(expected = "not a register")]
    fn enable_on_non_register_rejected() {
        Circuit::build("t", || {
            input::<Signal<4>>("a").enable(input("en"));
        });
    }

    #[test]
    fn dce_drops_unused_logic_keeps_inputs() {
        let c = Circuit::build("t", || {
            let a: Signal<4> = input("a");
            let _unused: Signal<4> = input("b");
            let _dead = (a + a).named("dead");
            output("o", !a);
        });
        let live: Vec<_> = c.order.iter().map(|&i| c.names[i.0].as_str()).collect();
        assert_eq!(live.len(), 4, "{live:?}");
        assert!(live.contains(&"b") && !live.contains(&"dead"));
    }

    #[test]
    fn topo_order_puts_inputs_first_and_cuts_at_registers() {
        let c = Circuit::build("t", || {
            let spec = RegSpec::new(input("clk"));
            output("o", reg_fb(&spec, |q: Signal<4>| q + constant(1)));
        });
        let pos = |id: ir::NodeId| c.order.iter().position(|&x| x == id).unwrap();
        for &id in &c.order {
            if !matches!(c.node(id).op, Op::Reg { .. }) {
                assert!(c.node(id).inputs.iter().all(|&i| pos(i) < pos(id)));
            }
        }
    }

    #[test]
    #[should_panic(expected = "combinational loop: `w` -> `x` -> `w`")]
    fn combinational_loop_reported_by_name() {
        Circuit::build("t", || {
            let a: Signal<4> = input("a");
            let w = Wire::<4>::new();
            w.q().named("w");
            let x = (w.q() + a).named("x");
            w.assign(x);
            output("o", x);
        });
    }

    #[test]
    fn names_are_unique() {
        let c = Circuit::build("t", || {
            let a: Signal<4> = input("a");
            let x = (!a).named("a");
            let y = (x + a).named("y");
            let z = (y ^ a).named("y");
            output("y", z & x);
        });
        let mut names: Vec<_> = c.order.iter().map(|&i| c.names[i.0].clone()).collect();
        assert!(names.contains(&"a_1".into()) && names.contains(&"y_1".into()) && names.contains(&"_t0".into()));
        names.sort();
        names.dedup();
        assert_eq!(names.len(), c.order.len());
    }

    #[test]
    #[should_panic(expected = "duplicate port name `a`")]
    fn duplicate_ports_rejected() {
        Circuit::build("t", || {
            let a: Signal<1> = input("a");
            output("a", a);
        });
    }

    #[test]
    #[should_panic(expected = "outside 1..=64")]
    fn width_over_64_rejected() {
        Circuit::build("t", || {
            with_builder(|b| b.push(Op::Input("a".into()), &[], 65));
        });
    }

    #[test]
    #[should_panic(expected = "width mismatch")]
    fn add_width_mismatch_rejected() {
        Circuit::build("t", || {
            with_builder(|b| {
                let a = b.push(Op::Input("a".into()), &[], 4);
                let c = b.push(Op::Input("c".into()), &[], 3);
                b.push(Op::Add, &[a, c], 4);
            })
        });
    }
}
