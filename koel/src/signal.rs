use crate::domain::{Domain, Sys};
use crate::ir::{Op, Raw, with_builder};
use std::fmt;
use std::marker::PhantomData;
use std::ops::{Add, BitAnd, BitOr, BitXor, Not, Sub};

/// A `W`-bit value in clock domain `D`, in the circuit being elaborated.
/// A cheap `Copy` handle. `D` defaults to [`Sys`]; it exists only in the
/// Rust types and is erased in the Verilog.
pub struct Signal<const W: usize, D = Sys>(pub(crate) Raw, PhantomData<fn() -> D>);

impl<const W: usize, D> Clone for Signal<W, D> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<const W: usize, D> Copy for Signal<W, D> {}

impl<const W: usize, D> fmt::Debug for Signal<W, D> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Signal<{W}, {}>({:?})", std::any::type_name::<D>(), self.0.id)
    }
}

impl<const W: usize, D> Signal<W, D> {
    pub(crate) fn from_raw(r: Raw) -> Self {
        Signal(r, PhantomData)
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

pub(crate) fn node<const O: usize, D>(op: Op, ins: &[Raw]) -> Signal<O, D> {
    Signal::from_raw(with_builder(|b| b.push(op, ins, O)))
}

macro_rules! binop {
    ($($trait:ident $method:ident $op:ident),*) => {$(
        impl<const W: usize, D: Domain> $trait for Signal<W, D> {
            type Output = Signal<W, D>;
            fn $method(self, rhs: Self) -> Self {
                node(Op::$op, &[self.0, rhs.0])
            }
        }
    )*};
}
binop!(Add add Add, Sub sub Sub, BitAnd bitand And, BitOr bitor Or, BitXor bitxor Xor);

impl<const W: usize, D: Domain> Not for Signal<W, D> {
    type Output = Signal<W, D>;
    fn not(self) -> Self {
        node(Op::Not, &[self.0])
    }
}

impl<const W: usize, D: Domain> Signal<W, D> {
    pub fn eq(self, rhs: Self) -> Signal<1, D> {
        node(Op::Eq, &[self.0, rhs.0])
    }

    /// Unsigned less-than.
    pub fn lt(self, rhs: Self) -> Signal<1, D> {
        node(Op::Lt, &[self.0, rhs.0])
    }

    /// Zero-extend to `N` bits. Panics at elaboration if `N < W`.
    pub fn zext<const N: usize>(self) -> Signal<N, D> {
        node(Op::Zext, &[self.0])
    }

    /// Sign-extend to `N` bits. Panics at elaboration if `N < W`.
    pub fn sext<const N: usize>(self) -> Signal<N, D> {
        node(Op::Sext, &[self.0])
    }

    /// Bits `hi..=lo` as an `N`-bit signal. Panics at elaboration unless
    /// `lo <= hi < W` and `N == hi - lo + 1`. `N` is usually inferred.
    pub fn bits<const N: usize>(self, hi: usize, lo: usize) -> Signal<N, D> {
        node(Op::Select { hi, lo }, &[self.0])
    }

    pub fn bit(self, i: usize) -> Signal<1, D> {
        self.bits(i, i)
    }

    /// `{self, lo}`: `self` becomes the high bits. `N` must equal `W + V`.
    pub fn concat<const V: usize, const N: usize>(self, lo: Signal<V, D>) -> Signal<N, D> {
        node(Op::Concat, &[self.0, lo.0])
    }
}

/// A constant in any domain; the domain is inferred from where it is used.
pub fn constant<const W: usize, D: Domain>(value: u64) -> Signal<W, D> {
    node(Op::Const(value), &[])
}

/// Types that can be a module input port.
pub trait Port {
    fn input(name: &str) -> Self;
}

impl<const W: usize, D> Port for Signal<W, D> {
    fn input(name: &str) -> Self {
        node(Op::Input(name.into()), &[])
    }
}

/// Declare an input port.
pub fn input<P: Port>(name: &str) -> P {
    P::input(name)
}

/// Declare an output port driven by `s`.
pub fn output<const W: usize, D>(name: &str, s: Signal<W, D>) {
    node::<W, D>(Op::Output(name.into()), &[s.0]);
}
