//! Method lookup for comparisons inside #[koel::module] and #[koel::formal].
use crate::{Domain, Operand, Signal};

/// Borrow both operands in source order, just like Rust comparisons.
pub struct Cmp<'a, L: ?Sized, R: ?Sized>(pub &'a L, pub &'a R);

// The macro calls methods on &Cmp. Native comparisons win at this level.
// Use each operator directly to preserve custom comparisons and unordered floats.
impl<L: ?Sized + PartialEq<R>, R: ?Sized> Cmp<'_, L, R> {
    pub fn __koel_eq(&self) -> bool {
        self.0 == self.1
    }
    pub fn __koel_ne(&self) -> bool {
        self.0 != self.1
    }
}

impl<L: ?Sized + PartialOrd<R>, R: ?Sized> Cmp<'_, L, R> {
    pub fn __koel_lt(&self) -> bool {
        self.0 < self.1
    }
    pub fn __koel_le(&self) -> bool {
        self.0 <= self.1
    }
    pub fn __koel_gt(&self) -> bool {
        self.0 > self.1
    }
    pub fn __koel_ge(&self) -> bool {
        self.0 >= self.1
    }
}

// If the native methods don't apply, autoderef selects this by-value fallback.
impl<L: ?Sized, R: ?Sized> Copy for Cmp<'_, L, R> {}
impl<L: ?Sized, R: ?Sized> Clone for Cmp<'_, L, R> {
    fn clone(&self) -> Self {
        *self
    }
}

// Check Operand after method selection so a mismatch gets Koel's width/domain
// diagnostic instead of an error about missing methods on Cmp.
macro_rules! comparisons {
    ($($dispatch:ident => $op:ident),*) => {$(
        fn $dispatch(self) -> Signal<1, D>
        where
            Self::Right: Operand<Signal<W, D>>,
        {
            let (left, right) = self.operands();
            left.$op(right)
        }
    )*};
}

pub trait HardwareCmp<const W: usize, D: Domain>: Sized {
    type Right;
    fn operands(self) -> (Signal<W, D>, Self::Right);

    comparisons!(__koel_eq => eq, __koel_ne => ne, __koel_lt => lt,
                 __koel_le => le, __koel_gt => gt, __koel_ge => ge);
}

impl<const W: usize, D: Domain, R: Copy> HardwareCmp<W, D> for Cmp<'_, Signal<W, D>, R> {
    type Right = R;
    fn operands(self) -> (Signal<W, D>, R) {
        (*self.0, *self.1)
    }
}
