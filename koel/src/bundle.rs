//! Bundles: structs of signals that register, mux and cross as one value.

use crate::domain::{Domain, Sys};
use crate::ir::{Op, Raw, with_builder};
use crate::signal::Signal;

/// A group of signals all in domain `D`. Implement with `#[derive(Bundle)]`;
/// every field must itself be a `Bundle<D>` (a `Signal<_, D>` or a nested bundle).
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a bundle of signals in clock domain `{D}`",
    note = "every field must be a `Signal<_, {D}>`; cross domains with `sync2` first"
)]
pub trait Bundle<D>: Operand<Self> + Sized {
    /// Build `Self` from one leaf per signal, in field order. `leaf` gets the width.
    #[doc(hidden)]
    fn from_leaves(leaf: &mut dyn FnMut(usize) -> Raw) -> Self;
    /// Push every leaf, in field order.
    #[doc(hidden)]
    fn leaves(&self, out: &mut Vec<Raw>);
}

impl<const W: usize, D> Bundle<D> for Signal<W, D> {
    fn from_leaves(leaf: &mut dyn FnMut(usize) -> Raw) -> Self {
        Signal::from_raw(leaf(W))
    }
    fn leaves(&self, out: &mut Vec<Raw>) {
        out.push(self.0);
    }
}

pub(crate) fn leaves<D, B: Bundle<D>>(b: &B) -> Vec<Raw> {
    let mut v = Vec::new();
    b.leaves(&mut v);
    v
}

/// A matching signal or bundle, or an integer or `#[derive(Enum)]` variant for a signal.
/// Restrict conversions so one signal branch determines the type of a nested mux.
#[diagnostic::on_unimplemented(
    message = "expected `{B}` or a compatible integer, found `{Self}`",
    note = "signals must match in width and clock domain",
    note = "a struct needs `#[derive(Bundle)]`, and an enum needs `#[derive(Enum)]`"
)]
pub trait Operand<B> {
    /// Elaborate this operand, panicking if an integer does not fit.
    fn into_operand(self) -> B;
}

// `derive(Bundle)` emits the same impl. A blanket `impl<B> Operand<B> for B` would also
// cover enums, and then rustc can't infer the signal type of `mux(sel, State::A, State::B)`.
impl<const W: usize, D> Operand<Signal<W, D>> for Signal<W, D> {
    fn into_operand(self) -> Self {
        self
    }
}

/// `sel ? a : b`, field by field for a bundle.
/// Either signal branch may be an integer or a `#[derive(Enum)]` variant. When both
/// are, the width comes from where the result is used, or from a type on the result.
pub fn mux<D: Domain, B: Bundle<D>>(
    sel: Signal<1, D>,
    a: impl Operand<B>,
    b: impl Operand<B>,
) -> B {
    let a = leaves(&a.into_operand());
    let b = leaves(&b.into_operand());
    let mut i = 0;
    B::from_leaves(&mut |w| {
        let r = with_builder(|bld| bld.push(Op::Mux, &[sel.0, a[i], b[i]], w));
        i += 1;
        r
    })
}

/// Valid-only stream of `W`-bit words. Not `Copy`: passing it to a consumer
/// moves it, so one producer cannot silently feed two consumers.
#[derive(crate::Bundle)]
pub struct Stream<const W: usize, D = Sys> {
    pub valid: Signal<1, D>,
    pub data: Signal<W, D>,
}
