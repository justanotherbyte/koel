use crate::ir::{Op, Raw, with_builder};
use std::ops::{Add, BitAnd, BitOr, BitXor, Not, Sub};

/// A `W`-bit value in the circuit being elaborated. A cheap `Copy` handle.
#[derive(Clone, Copy, Debug)]
pub struct Signal<const W: usize>(pub(crate) Raw);

pub(crate) fn node<const O: usize>(op: Op, ins: &[Raw]) -> Signal<O> {
    Signal(with_builder(|b| b.push(op, ins, O)))
}

macro_rules! binop {
    ($($trait:ident $method:ident $op:ident),*) => {$(
        impl<const W: usize> $trait for Signal<W> {
            type Output = Signal<W>;
            fn $method(self, rhs: Self) -> Self {
                node(Op::$op, &[self.0, rhs.0])
            }
        }
    )*};
}
binop!(Add add Add, Sub sub Sub, BitAnd bitand And, BitOr bitor Or, BitXor bitxor Xor);

impl<const W: usize> Not for Signal<W> {
    type Output = Signal<W>;
    fn not(self) -> Self {
        node(Op::Not, &[self.0])
    }
}

impl<const W: usize> Signal<W> {
    pub fn eq(self, rhs: Self) -> Signal<1> {
        node(Op::Eq, &[self.0, rhs.0])
    }

    /// Unsigned less-than.
    pub fn lt(self, rhs: Self) -> Signal<1> {
        node(Op::Lt, &[self.0, rhs.0])
    }

    /// Zero-extend to `N` bits. Panics at elaboration if `N < W`.
    pub fn zext<const N: usize>(self) -> Signal<N> {
        node(Op::Zext, &[self.0])
    }

    /// Sign-extend to `N` bits. Panics at elaboration if `N < W`.
    pub fn sext<const N: usize>(self) -> Signal<N> {
        node(Op::Sext, &[self.0])
    }

    /// Bits `hi..=lo` as an `N`-bit signal. Panics at elaboration unless
    /// `lo <= hi < W` and `N == hi - lo + 1`. `N` is usually inferred.
    pub fn bits<const N: usize>(self, hi: usize, lo: usize) -> Signal<N> {
        node(Op::Select { hi, lo }, &[self.0])
    }

    pub fn bit(self, i: usize) -> Signal<1> {
        self.bits(i, i)
    }

    /// `{self, lo}`: `self` becomes the high bits. `N` must equal `W + V`.
    pub fn concat<const V: usize, const N: usize>(self, lo: Signal<V>) -> Signal<N> {
        node(Op::Concat, &[self.0, lo.0])
    }

    /// Name this node in generated Verilog. Overwrites an earlier name.
    pub fn named(self, name: &str) -> Self {
        with_builder(|b| b.node_mut(self.0).name = Some(name.into()));
        self
    }

    /// Name this node unless it already has one. Used by `#[koel::module]`.
    pub(crate) fn name_if_unnamed(self, name: &str) -> Self {
        with_builder(|b| {
            let n = &mut b.node_mut(self.0).name;
            if n.is_none() {
                *n = Some(name.into());
            }
        });
        self
    }
}

pub fn constant<const W: usize>(value: u64) -> Signal<W> {
    node(Op::Const(value), &[])
}

/// `sel ? a : b`
pub fn mux<const W: usize>(sel: Signal<1>, a: Signal<W>, b: Signal<W>) -> Signal<W> {
    node(Op::Mux, &[sel.0, a.0, b.0])
}

/// Types that can be a module input port.
pub trait Port {
    fn input(name: &str) -> Self;
}

impl<const W: usize> Port for Signal<W> {
    fn input(name: &str) -> Self {
        node(Op::Input(name.into()), &[])
    }
}

/// Declare an input port.
pub fn input<P: Port>(name: &str) -> P {
    P::input(name)
}

/// Declare an output port driven by `s`.
pub fn output<const W: usize>(name: &str, s: Signal<W>) {
    node::<W>(Op::Output(name.into()), &[s.0]);
}
