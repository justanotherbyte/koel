//! Values from the previous cycle, for properties. Plain koel logic, no new IR.
//!
//! ```
//! use koel::formal::{implies, past, past_valid, props};
//! use koel::prelude::*;
//!
//! #[koel::module]
//! fn counter(clk: Clock, rst: Reset) -> Signal<8> {
//!     let spec = RegSpec::new(clk).reset(rst);
//!     let count = reg_fb(&spec, |q: Signal<8>| q + 1);
//!     let counted = past_valid(&spec) & !past(&spec, rst);
//!     props(&spec).assert("steps", implies(counted, count.eq(past(&spec, count) + 1)));
//!     count
//! }
//! # counter::circuit();
//! ```

use crate::domain::Domain;
use crate::reg::{RegSpec, reg};
use crate::signal::{Signal, constant};

/// `x` one cycle ago, from a register with no reset: on the first cycle it is
/// any value, so gate a property that uses it with [`past_valid`].
pub fn past<const W: usize, D: Domain>(spec: &RegSpec<D>, x: Signal<W, D>) -> Signal<W, D> {
    reg(&spec.without_reset(), x)
}

/// 0 on the first cycle and on the cycle after a reset, 1 after that. With an async
/// reset it is also 0 while the reset is high.
///
/// # Panics
/// Panics if `spec` has no reset: without one, the register's first value is free.
#[track_caller]
pub fn past_valid<D: Domain>(spec: &RegSpec<D>) -> Signal<1, D> {
    assert!(
        spec.parts().1.is_some(),
        "koel: past_valid needs a RegSpec with a reset"
    );
    reg(spec, constant(1))
}

/// `x` went from 0 to 1.
pub fn rose<D: Domain>(spec: &RegSpec<D>, x: Signal<1, D>) -> Signal<1, D> {
    x & !past(spec, x)
}

/// `x` went from 1 to 0.
pub fn fell<D: Domain>(spec: &RegSpec<D>, x: Signal<1, D>) -> Signal<1, D> {
    !x & past(spec, x)
}

/// `x` is the same as one cycle ago.
pub fn stable<const W: usize, D: Domain>(spec: &RegSpec<D>, x: Signal<W, D>) -> Signal<1, D> {
    x.eq(past(spec, x))
}

/// `x` differs from one cycle ago.
pub fn changed<const W: usize, D: Domain>(spec: &RegSpec<D>, x: Signal<W, D>) -> Signal<1, D> {
    x.ne(past(spec, x))
}

/// `b` holds whenever `a` does: `!a | b`.
pub fn implies<D: Domain>(a: Signal<1, D>, b: Signal<1, D>) -> Signal<1, D> {
    !a | b
}
