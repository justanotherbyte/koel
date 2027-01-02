use std::fmt;
use std::marker::PhantomData;
use std::ops::{Add, BitAnd, BitOr, BitXor, Not, Shl, Shr, Sub};

use crate::bits::Bits;
use crate::bundle::Operand;
use crate::domain::{Domain, Sys};
use crate::ir::{Op, Raw, try_with_builder, with_builder};

/// A `W`-bit value in clock domain `D`, in the circuit being elaborated.
/// A cheap `Copy` handle. `D` defaults to [`Sys`]; it exists only in the
/// Rust types and is erased in the Verilog.
///
/// Logical shifts (`q << 1`, `q >> 1`) take a `usize` count and preserve width
/// and domain. Vacated bits are zero, so shifts by `W` or more yield zero.
///
/// Use `try_from` for checked integer conversions during elaboration.
/// A failed conversion leaves the circuit unchanged.
///
/// ```
/// use koel::prelude::*;
/// Circuit::build("increment", || {
///     let a: Signal<8> = input("a");
///     let limit = Signal::<8>::try_from(200).unwrap();
///     assert!(Signal::<8>::try_from(256).is_err());
///     output("y", mux(a.lt(limit), a + 1, 0));
/// });
/// ```
///
/// The default port kind is data. Only data signals support logic operations.
pub struct Signal<const W: usize = 1, D = Sys, K = Data>(
    pub(crate) Raw,
    PhantomData<fn() -> (D, K)>,
);

#[doc(hidden)]
pub enum Data {}

// Deriving these would require the domain and port markers to be Clone + Copy.
impl<const W: usize, D, K> Clone for Signal<W, D, K> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<const W: usize, D, K> Copy for Signal<W, D, K> {}

impl<const W: usize, D, K> fmt::Debug for Signal<W, D, K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple(std::any::type_name::<Self>())
            .field(&self.0.id)
            .finish()
    }
}

impl<const W: usize, D, K> Signal<W, D, K> {
    pub(crate) fn from_raw(r: Raw) -> Self {
        Signal(r, PhantomData)
    }

    pub(crate) fn input_node(name: &str) -> Self {
        Self::from_raw(with_builder(|b| b.push(Op::Input(name.into()), &[], W)))
    }
}

impl<const W: usize, D> Signal<W, D> {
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
        impl<const W: usize, D: Domain, R: Operand<Self>> $trait<R> for Signal<W, D> {
            type Output = Signal<W, D>;
            fn $method(self, rhs: R) -> Self {
                node(Op::$op, &[self.0, rhs.into_operand().0])
            }
        }
    )*};
}
binop!(Add add Add, Sub sub Sub, BitAnd bitand And, BitOr bitor Or, BitXor bitxor Xor);

impl<const W: usize, D: Domain> Shl<usize> for Signal<W, D> {
    type Output = Self;

    fn shl(self, amount: usize) -> Self {
        node(Op::Shl(amount), &[self.0])
    }
}

impl<const W: usize, D: Domain> Shr<usize> for Signal<W, D> {
    type Output = Self;

    fn shr(self, amount: usize) -> Self {
        node(Op::Shr(amount), &[self.0])
    }
}

impl<const W: usize, D: Domain> Not for Signal<W, D> {
    type Output = Signal<W, D>;
    fn not(self) -> Self {
        node(Op::Not, &[self.0])
    }
}

impl<const W: usize, D: Domain> Signal<W, D> {
    pub fn eq(self, rhs: impl Operand<Self>) -> Signal<1, D> {
        node(Op::Eq, &[self.0, rhs.into_operand().0])
    }

    /// Unsigned less-than.
    pub fn lt(self, rhs: impl Operand<Self>) -> Signal<1, D> {
        node(Op::Lt, &[self.0, rhs.into_operand().0])
    }

    /// Not equal.
    pub fn ne(self, rhs: impl Operand<Self>) -> Signal<1, D> {
        !self.eq(rhs)
    }

    /// Unsigned greater-than.
    pub fn gt(self, rhs: impl Operand<Self>) -> Signal<1, D> {
        rhs.into_operand().lt(self)
    }

    /// Unsigned less-than or equal.
    pub fn le(self, rhs: impl Operand<Self>) -> Signal<1, D> {
        !self.gt(rhs)
    }

    /// Unsigned greater-than or equal.
    pub fn ge(self, rhs: impl Operand<Self>) -> Signal<1, D> {
        !self.lt(rhs)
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
    /// `lo <= hi < W` and `N == hi - lo + 1`. In `#[koel::module]`, `N` comes from `hi` and `lo`
    /// if both are integer literals. Otherwise it is usually inferred.
    pub fn bits<const N: usize>(self, hi: usize, lo: usize) -> Signal<N, D> {
        node(Op::Select { hi, lo }, &[self.0])
    }

    /// `bits` with its width computed from `hi` and `lo`. `cat!` calls this.
    #[doc(hidden)]
    pub fn __koel_slice(self, hi: usize, lo: usize) -> Part<D> {
        let width = hi.saturating_add(1).saturating_sub(lo);
        let raw = with_builder(|b| b.push(Op::Select { hi, lo }, &[self.0], width));
        Part(raw, PhantomData)
    }

    /// Bit `i`, where `i` is a `usize` or a signal of any width in the same
    /// clock domain.
    ///
    /// A `usize` panics at elaboration unless `i < W`. A signal index that
    /// reaches `W` or more gives 0, like `self >> i`.
    ///
    /// ```
    /// use koel::prelude::*;
    /// let c = Circuit::build("pick", || {
    ///     let x: Signal<8> = input("x");
    ///     let idx: Signal<3> = input("idx");
    ///     output("top", x.bit(7));
    ///     output("y", x.bit(idx));
    /// });
    /// assert!(koel::hdl::verilog::emit(&c).contains("x[idx]"));
    /// ```
    pub fn bit(self, i: impl BitIndex<D>) -> Signal<1, D> {
        i.bit_of(self)
    }

    /// `{self, lo}`: `self` becomes the high bits. `N` must equal `W + V`.
    /// The [`cat!`](crate::cat!) macro joins any number of signals.
    pub fn concat<const V: usize, const N: usize>(self, lo: Signal<V, D>) -> Signal<N, D> {
        node(Op::Concat, &[self.0, lo.0])
    }

    /// `bits[0]` is the LSB. Same as Verilog `{bits[W-1], ..., bits[0]}`.
    ///
    /// ```
    /// use koel::prelude::*;
    /// let c = Circuit::build("reverse", || {
    ///     let a: Signal<4> = input("a");
    ///     output("y", Signal::<4>::from_bits(std::array::from_fn(|i| a.bit(3 - i))));
    /// });
    /// assert!(koel::hdl::verilog::emit(&c).contains("{"));
    /// ```
    pub fn from_bits(bits: [Signal<1, D>; W]) -> Self {
        let raws: Vec<Raw> = bits.iter().rev().map(|b| b.0).collect();
        node(Op::Concat, &raws)
    }

    /// Copy of `self` with bits `lo + N - 1 ..= lo` replaced by `value`.
    /// `self` is unchanged. Panics at elaboration unless `lo + N <= W`.
    ///
    /// ```
    /// use koel::prelude::*;
    /// let c = Circuit::build("patch", || {
    ///     let a: Signal<8> = input("a");
    ///     let nib: Signal<4> = input("nib");
    ///     output("y", a.with_bits(2, nib));
    /// });
    /// assert!(koel::hdl::verilog::emit(&c).contains("{_t0, nib, _t1}"));
    /// ```
    pub fn with_bits<const N: usize>(self, lo: usize, value: Signal<N, D>) -> Self {
        let hi = lo + N - 1;
        assert!(
            hi < W,
            "koel: with_bits: bits {hi}..={lo} do not fit in {W} bits"
        );
        if N == W {
            return Signal::from_raw(value.0);
        }

        // `bits::<N>` needs a compile-time width; these slice widths are only known at runtime.
        let slice =
            |hi, lo| with_builder(|b| b.push(Op::Select { hi, lo }, &[self.0], hi - lo + 1));

        let mut parts = Vec::new();
        if hi + 1 < W {
            parts.push(slice(W - 1, hi + 1)); // bits above `value`
        }
        parts.push(value.0);
        if lo > 0 {
            parts.push(slice(lo - 1, 0)); // bits below `value`
        }
        node(Op::Concat, &parts)
    }

    /// Copy of `self` with bit `i` replaced by `b`. See [`Signal::with_bits`].
    pub fn with_bit(self, i: usize, b: Signal<1, D>) -> Self {
        self.with_bits(i, b)
    }
}

/// One operand of `cat!`: a signal in domain `D` whose width isn't in its type.
#[doc(hidden)]
pub struct Part<D>(Raw, PhantomData<fn() -> D>);

impl<D: Domain> Part<D> {
    pub fn new<const W: usize>(s: Signal<W, D>) -> Self {
        Part(s.0, PhantomData)
    }
}

/// `parts[0]` becomes the high bits. `cat!` calls this.
#[doc(hidden)]
pub fn cat_parts<const N: usize, const P: usize, D: Domain>(parts: [Part<D>; P]) -> Signal<N, D> {
    node(Op::Concat, &parts.map(|p| p.0))
}

/// An index for [`Signal::bit`]: a constant `usize`, or a signal in domain `D`.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot index a bit of a signal in clock domain `{D}`",
    note = "the index must be a `usize` or a `Signal<_, {D}>`; cross domains with `sync2` first"
)]
pub trait BitIndex<D> {
    /// Elaborate the bit of `x` at this index.
    fn bit_of<const W: usize>(self, x: Signal<W, D>) -> Signal<1, D>;
}

impl<D: Domain> BitIndex<D> for usize {
    fn bit_of<const W: usize>(self, x: Signal<W, D>) -> Signal<1, D> {
        x.bits(self, self)
    }
}

impl<const S: usize, D: Domain> BitIndex<D> for Signal<S, D> {
    fn bit_of<const W: usize>(self, x: Signal<W, D>) -> Signal<1, D> {
        node(Op::BitSelect, &[x.0, self.0])
    }
}

/// Why an integer could not be elaborated as a signal.
#[derive(Debug, PartialEq, Eq)]
pub enum ConstantError {
    /// The signal width is 0.
    InvalidWidth(usize),
    /// The integer is negative or larger than the unsigned signal can hold.
    OutOfRange { value: String, width: usize },
    /// No circuit is being built on this thread.
    OutsideElaboration,
}

impl fmt::Display for ConstantError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidWidth(w) => write!(f, "width {w} is invalid, signals are at least 1 bit"),
            Self::OutOfRange { value, width } => {
                write!(f, "constant {value} does not fit in {width} unsigned bits")
            }
            Self::OutsideElaboration => f.write_str("constant used outside module elaboration"),
        }
    }
}

impl std::error::Error for ConstantError {}

/// Create a constant in the inferred clock domain.
///
/// # Panics
/// Panics outside elaboration or if the width or value is invalid.
/// Use `Signal::try_from` for a checked conversion.
/// Integers of any type and [`Bits`] of any width up to `W` work: `constant(1)`,
/// `constant(Bits::from_hex("dead_beef"))`. Narrower values are zero-extended.
pub fn constant<const W: usize, D: Domain>(value: impl Operand<Signal<W, D>>) -> Signal<W, D> {
    value.into_operand()
}

/// `value` is `None` for a negative integer.
fn checked_constant<const W: usize, D: Domain>(
    value: Option<Bits>,
    shown: impl fmt::Display,
) -> Result<Signal<W, D>, ConstantError> {
    if W == 0 {
        return Err(ConstantError::InvalidWidth(W));
    }
    let shown = shown.to_string();
    let bits = value
        .filter(|b| b.min_width() <= W)
        .ok_or(ConstantError::OutOfRange {
            value: shown,
            width: W,
        })?
        .zext(W);
    try_with_builder(|b| Signal::from_raw(b.push(Op::Const(bits), &[], W)))
        .ok_or(ConstantError::OutsideElaboration)
}

impl<const W: usize, D: Domain> TryFrom<Bits> for Signal<W, D> {
    type Error = ConstantError;
    fn try_from(value: Bits) -> Result<Self, Self::Error> {
        let shown = format!("{value:#x}");
        checked_constant(Some(value), shown)
    }
}

impl<const W: usize, D: Domain> Operand<Signal<W, D>> for Bits {
    fn into_operand(self) -> Signal<W, D> {
        Signal::try_from(self).unwrap_or_else(|err| panic!("koel: {err}"))
    }
}

macro_rules! from_integer {
    ($($ty:ty),*) => {$(
        impl<const W: usize, D: Domain> crate::comparison::HardwareCmp<W, D>
            for crate::comparison::Cmp<'_, $ty, Signal<W, D>>
        {
            type Right = Signal<W, D>;
            fn operands(self) -> (Signal<W, D>, Signal<W, D>) {
                ((*self.0).into_operand(), *self.1)
            }
        }

        impl<const W: usize, D: Domain> TryFrom<$ty> for Signal<W, D> {
            type Error = ConstantError;
            fn try_from(value: $ty) -> Result<Self, Self::Error> {
                checked_constant(u128::try_from(value).ok().map(Bits::from), value)
            }
        }

        impl<const W: usize, D: Domain> Operand<Signal<W, D>> for $ty {
            fn into_operand(self) -> Signal<W, D> {
                Signal::try_from(self).unwrap_or_else(|err| panic!("koel: {err}"))
            }
        }
    )*};
}
from_integer!(
    u8, u16, u32, u64, u128, usize, i8, i16, i32, i64, i128, isize
);

/// Types that can be a module input port. Only koel and `derive(Interface)` implement it.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a koel port type",
    note = "use `Clock`, `Reset`, `Signal`, `Inout`, or a `#[derive(Interface)]` struct of them"
)]
pub trait Port: crate::pins::Shaped {
    fn input(name: &str) -> Self;
    /// Push the signal for each input port that `input(name)` declares.
    #[doc(hidden)]
    fn connect(&self, name: &str, out: &mut Vec<(String, Raw)>);
}

impl<const W: usize, D> Port for Signal<W, D> {
    fn input(name: &str) -> Self {
        Self::input_node(name)
    }
    fn connect(&self, name: &str, out: &mut Vec<(String, Raw)>) {
        out.push((name.into(), self.0));
    }
}

/// Declare an input port. A matching operand can infer its width and domain.
///
/// For an explicit type, use `Signal::<8>::input("a")` with [`Port`] in scope.
/// Generic code over `P: Port` can call `P::input(name)`.
pub fn input<const W: usize, D, K>(name: &str) -> Signal<W, D, K>
where
    Signal<W, D, K>: Port,
{
    Port::input(name)
}

/// Declare an output port driven by `s`.
pub fn output<const W: usize, D>(name: &str, s: Signal<W, D>) {
    node::<W, D>(Op::Output(name.into()), &[s.0]);
}
