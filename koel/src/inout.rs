//! Bidirectional ports.

use std::marker::PhantomData;

use crate::bundle::Operand;
use crate::domain::{Domain, Sys};
use crate::ir::{Op, Raw, with_builder};
use crate::pins::{Shape, Shaped};
use crate::signal::{Port, Signal};

/// A `W`-bit `inout` port. Use it as a module parameter.
///
/// [`q`](Self::q) reads the pin in domain `D`. [`drive`](Self::drive) takes the port by
/// value, so a module can drive it at most once. A port that is never driven stays
/// released. To let a called module or an extern cell drive it, pass the port on.
///
/// ```
/// use koel::prelude::*;
///
/// #[koel::module]
/// fn open_drain(clk: Clock, low: Signal<1>, sda: Inout<1, Async>) -> Signal<1> {
///     let level = sync2(&RegSpec::new(clk), sda.q());
///     sda.drive(low, 0);
///     level
/// }
///
/// let v = koel::hdl::verilog::emit(&open_drain::circuit());
/// assert!(v.contains("inout wire sda"));
/// assert!(v.contains("assign sda = low ? _t0 : 1'bz;"));
/// ```
#[derive(Debug)]
pub struct Inout<const W: usize = 1, D = Sys>(Raw, PhantomData<fn() -> D>);

impl<const W: usize, D> Inout<W, D> {
    /// The value on the pin, whoever drives it.
    pub fn q(&self) -> Signal<W, D> {
        Signal::from_raw(self.0)
    }

    /// Drive `value` while `en` is 1, and release the pin while it is 0.
    /// Both may come from any one clock domain.
    ///
    /// The pin reads back what is driven, so logic from [`q`](Self::q) to `en` or `value`
    /// needs a register on the way. Without one, elaboration panics with a combinational loop.
    pub fn drive<E: Domain>(self, en: Signal<1, E>, value: impl Operand<Signal<W, E>>) {
        let value = value.into_operand();
        with_builder(|b| {
            let inputs = [b.own(en.0), b.own(value.0)];
            b.node_mut(self.0).inputs.extend(inputs);
        });
    }
}

impl<const W: usize, D> Shaped for Inout<W, D> {
    const SHAPE: Shape = Shape::Leaf(W);
    const HAS_INOUT: bool = true;
}

impl<const W: usize, D> Port for Inout<W, D> {
    fn input(name: &str) -> Self {
        let raw = with_builder(|b| b.push(Op::Inout(name.into()), &[], W));
        Inout(raw, PhantomData)
    }
    fn connect(&self, name: &str, out: &mut Vec<(String, Raw)>) {
        out.push((name.into(), self.0));
    }
}
