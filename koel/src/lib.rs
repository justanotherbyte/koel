//! koel: a Rust eDSL for hardware design.
//!
//! Rust functions on [`Signal`]s build a circuit graph when they run. The
//! graph is checked, then printed as Verilog and simulated with Icarus or Verilator.
//!
//! `#[koel::module]` on `fn adder` adds an empty `struct adder {}` whose
//! `adder::circuit()` elaborates the function into a [`Circuit`]. Calling
//! `adder(..)` inside another module inlines it. `adder::modules()` keeps the hierarchy
//! instead, with one [`Circuit`] per module.
//!
//! ```
//! use koel::prelude::*;
//!
//! #[koel::module]
//! fn adder(a: Signal<4>, b: Signal<4>) -> (Signal<4>, Signal<1>) {
//!     let wide = a.zext::<5>() + b.zext::<5>();
//!     let sum = wide.bits(3, 0);
//!     let carry = wide.bit(4);
//!     (sum, carry)
//! }
//!
//! let c = adder::circuit();
//! assert!(koel::hdl::verilog::emit(&c).starts_with("module adder ("));
//!
//! let mut dut = Dut::<Icarus>::open(&c).unwrap();
//! dut.set("a", 9);
//! dut.set("b", 8);
//! dut.eval();
//! assert_eq!(dut.get("sum"), 1);
//! assert_eq!(dut.get("carry"), 1);
//! ```
//!
//! [`Dut`] runs the circuit on Icarus Verilog or Verilator; see [`sim`].
//!
//! Without the macro, use [`Circuit::build`] with [`input`] and [`output`].
//! Elaboration errors (width mismatch, unassigned register, combinational
//! loop, signal used outside elaboration) panic with a `koel:` message.

extern crate self as koel;

mod bits;
mod bundle;
mod circuit;
mod comparison;
#[cfg(doctest)]
mod compile_fail;
mod domain;
pub mod formal;
pub mod hdl;
mod inout;
mod interface;
pub mod ir;
mod mem;
pub mod pins;
mod reg;
mod select;
mod signal;
pub mod sim;
mod submodule;

pub use bits::{Bits, IntoBits};
pub use bundle::{Bundle, Operand, Stream, mux};
pub use circuit::Circuit;
pub use domain::{Async, Domain, Sys, assume_domain, sync_release, sync2};
pub use inout::Inout;
pub use interface::Interface;
pub use koel_macros::{
    Bundle, Domain, Enum, Interface, cat, extern_module, formal, module, pins, select, test, when,
};
pub use mem::{Mem, MemReader};
pub use reg::{Clock, Reg, RegSpec, Reset, Wire, Wires, reg, reg_fb};
pub use select::{Select, select};
pub use signal::{BitIndex, ConstantError, Port, Signal, constant, input, output};
pub use sim::{Dut, Icarus, Logic, Verilator};

#[doc(hidden)]
pub mod __private {
    use crate::Signal;
    pub use crate::comparison::{Cmp, HardwareCmp};
    pub use crate::pins::Shaped;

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

    /// `Slice::<8, true, _>(x.bits(7, 0)).__koel_sized()` is a `Signal<8>` if `x` is a
    /// `Signal`. Like `Named`, it returns any other type untouched. Reversed bounds are
    /// `Slice::<0, false, _>`, since no other method returns a `Signal<0>`.
    pub struct Slice<const W: usize, const ORDERED: bool, T>(pub T);

    #[diagnostic::on_unimplemented(message = "koel: `bits(hi, lo)` needs `hi >= lo`")]
    pub trait HiAtLeastLo {}
    impl<const W: usize, T> HiAtLeastLo for Slice<W, true, T> {}

    impl<const W: usize, const ORDERED: bool, D> Slice<W, ORDERED, Signal<W, D>> {
        pub fn __koel_sized(self) -> Signal<W, D>
        where
            Self: HiAtLeastLo,
        {
            self.0
        }
    }

    pub trait SliceAny {
        type Out;
        fn __koel_sized(self) -> Self::Out;
    }

    impl<const W: usize, const ORDERED: bool, T> SliceAny for Slice<W, ORDERED, T> {
        type Out = T;
        fn __koel_sized(self) -> T {
            self.0
        }
    }

    /// Bits needed for the largest discriminant, at least 1. `derive(Enum)` calls this.
    pub const fn enum_width(values: &[i128]) -> usize {
        let (mut i, mut width) = (0, 1);
        while i < values.len() {
            let v = values[i];
            assert!(
                v >= 0 && v <= u64::MAX as i128,
                "koel: enum discriminants must be non-negative and fit in 64 bits"
            );
            let bits = (i128::BITS - v.leading_zeros()) as usize;
            if bits > width {
                width = bits;
            }
            i += 1;
        }
        width
    }

    use crate::ir::{Op, Raw, with_builder};

    pub fn raw<const W: usize, D, K>(s: Signal<W, D, K>) -> Raw {
        s.0
    }

    pub fn signal<const W: usize, D, K>(r: Raw) -> Signal<W, D, K> {
        Signal::from_raw(r)
    }

    /// Instantiate extern `module`. `extern_module!` calls this with clocks first
    /// in `ins` and gets back one node per entry of `outs`, in order.
    pub fn instance(
        module: &str,
        files: &[&str],
        defines: &[&str],
        clocks: usize,
        ins: &[(&str, Raw)],
        outs: &[(&str, usize)],
    ) -> Vec<Raw> {
        let strings = |v: &[&str]| v.iter().map(|s| s.to_string()).collect();
        let op = Op::Instance {
            module: module.into(),
            files: files.iter().map(Into::into).collect(),
            defines: strings(defines),
            ports: ins.iter().map(|(p, _)| p.to_string()).collect(),
            clocks,
        };
        let raws: Vec<Raw> = ins.iter().map(|(_, r)| *r).collect();
        with_builder(|b| {
            let inst = b.push(op, &raws, 0);
            b.node_mut(inst).name = Some(format!("u_{module}"));
            outs.iter()
                .map(|&(port, width)| {
                    let out = b.push(Op::InstanceOut(port.into()), &[inst], width);
                    b.node_mut(out).name = Some(port.into());
                    out
                })
                .collect()
        })
    }

    pub use crate::ir::ModuleScope;
    pub use crate::submodule::Submodule;

    /// `modules()` of a `#[koel::module]`, given its `circuit()`.
    pub fn build_modules(
        flat: &crate::Circuit,
        name: &str,
        elaborate: fn(),
    ) -> Vec<crate::Circuit> {
        flat.check_dead_nodes();
        crate::Circuit::build_split(name, 0, elaborate)
    }

    /// Called by a module's `circuit()`: the module body it runs next is the top.
    pub fn enter_top() {
        with_builder(|b| b.top_pending = true);
    }

    pub use crate::interface::port_name;
    pub use crate::select::assert_unique_keys;
    pub use crate::signal::{Part, cat_parts};
}

pub mod prelude {
    pub use crate::{
        Async, Bits, Bundle, Circuit, Clock, Domain, Dut, Enum, Icarus, Inout, Interface, Logic,
        Mem, MemReader, Port, Reg, RegSpec, Reset, Signal, Stream, Sys, Verilator, Wire, Wires,
        cat, constant, input, mux, output, reg, reg_fb, select, sync_release, sync2, when,
    };
}

#[cfg(test)]
mod tests {
    // Not `super::*`: that would import `koel::test` over the built-in `#[test]`.
    use crate::ir::{self, Op, with_builder};
    use crate::prelude::*;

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
        assert!(
            c.nodes
                .iter()
                .any(|n| n.op == Op::Select { hi: 1, lo: 0 } && n.width == 2)
        );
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
            leaked = Some(Signal::<4>::input("a"));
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
            let cnt = reg_fb(&spec, |q: Signal<8>| q + constant(1))
                .enable(en)
                .reset_to(7);
            let r = Reg::<8>::new(&spec);
            let q = r.q();
            r.assign(cnt);
            output("o", reg(&spec, q));
        });
        let regs: Vec<_> = c
            .nodes
            .iter()
            .filter(|n| matches!(n.op, Op::Reg { .. }))
            .collect();
        assert_eq!(regs.len(), 3);
        assert!(matches!(
            regs[0].op,
            Op::Reg {
                ref reset_value,
                enable: Some(_),
                reset: Some(_),
                ..
            } if *reset_value == 7
        ));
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
            Signal::<4>::input("a").enable(input("en"));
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
        assert!(
            names.contains(&"a_1".into())
                && names.contains(&"y_1".into())
                && names.contains(&"_t0".into())
        );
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
    #[should_panic(expected = "has width 0")]
    fn width_zero_rejected() {
        Circuit::build("t", || {
            with_builder(|b| b.push(Op::Input("a".into()), &[], 0));
        });
    }

    #[test]
    fn wide_constants_and_reset_values_print_as_hex() {
        let c = Circuit::build("t", || {
            let spec = RegSpec::new(input("clk")).reset(input("rst"));
            let k: Signal<512> = constant(Bits::from_hex("1_0000_0000_0000_0000"));
            let q = reg(&spec, k).reset_to(Bits::ones(512));
            output("o", q + 1);
        });
        let v = crate::hdl::verilog::emit(&c);
        assert!(v.contains("512'h10000000000000000"), "{v}");
        assert!(v.contains(&format!("512'h{}", "f".repeat(128))), "{v}");
        assert!(v.contains("512'd1"), "{v}");
    }

    #[test]
    #[should_panic(expected = "reset value 0x100 needs 9 bits, more than the register's 8")]
    fn too_wide_reset_value_rejected() {
        Circuit::build("t", || {
            let spec = RegSpec::new(input("clk")).reset(input("rst"));
            let q: Signal<8> = reg(&spec, input("d")).reset_to(0x100);
            output("o", q);
        });
    }

    #[test]
    fn wide_constants_dedup_by_value() {
        let c = Circuit::build("t", || {
            let a: Signal<200> = constant(Bits::from(5u64));
            let b: Signal<200> = constant(5u128);
            let n: Signal<8> = constant(5);
            assert_eq!(a.0.id, b.0.id);
            assert_ne!(a.0.id, n.0.id);
        });
        assert_eq!(c.nodes.len(), 2);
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
