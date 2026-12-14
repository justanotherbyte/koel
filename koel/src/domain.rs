//! Clock domains as types. A [`Signal`] carries its domain `D`; binary ops,
//! `mux` and registers need every operand in the same domain, so a missing
//! synchroniser is a type error. [`sync2`] and [`assume_domain`] are the only
//! ways to move a signal to another domain.

use crate::ir::with_builder;
use crate::reg::{RegSpec, new_reg};
use crate::signal::Signal;

/// A clock domain. Declare one per clock: `#[derive(Domain)] struct Eth;`.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a clock domain",
    label = "signals in `{Self}` cannot be used in logic",
    note = "a `Signal<_, Async>` input pin must go through `koel::sync2` before use"
)]
pub trait Domain: 'static {}

/// The default domain: `Signal<W>` is `Signal<W, Sys>`.
#[derive(Clone, Copy, Debug, crate::Domain)]
pub struct Sys;

/// Marks input pins with no clock (buttons, UART RX). Not a [`Domain`]:
/// an `Async` signal is unusable until [`sync2`] moves it into one.
#[derive(Clone, Copy, Debug)]
pub struct Async;

/// Two-flop synchroniser into `B`. Both flops get `(* ASYNC_REG = "TRUE" *)`.
/// 1-bit only: syncing bits of a bus separately can tear the value.
pub fn sync2<A, B: Domain>(spec: &RegSpec<B>, s: Signal<1, A>) -> Signal<1, B> {
    let s0 = Signal::<1, B>::from_raw(new_reg(spec, 1, true)).named("sync_0");
    let s1 = Signal::<1, B>::from_raw(new_reg(spec, 1, true)).named("sync_1");
    with_builder(|b| {
        let d = b.own(s.0);
        b.node_mut(s0.0).inputs.push(d);
        let q0 = b.own(s0.0);
        b.node_mut(s1.0).inputs.push(q0);
    });
    s1
}

/// Relabel `s` as domain `B` without a synchroniser.
///
/// # Safety
/// Not memory safety: the caller takes responsibility for the crossing
/// (for example a config register that is static while `B` uses it).
/// Kept `unsafe` so every unchecked crossing is greppable in review.
pub unsafe fn assume_domain<A, B, const W: usize>(s: Signal<W, A>) -> Signal<W, B> {
    Signal::from_raw(s.0)
}
