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
pub trait Bundle<D>: Sized {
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

/// `sel ? a : b`, field by field for a bundle.
pub fn mux<D: Domain, B: Bundle<D>>(sel: Signal<1, D>, a: B, b: B) -> B {
    let (a, b) = (leaves(&a), leaves(&b));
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
