//! Clock domains as types. A [`Signal`] carries its domain `D`; binary ops,
//! `mux` and registers need every operand in the same domain, so a missing
//! synchroniser is a type error. [`sync2`], [`sync_release`] and [`assume_domain`] are the only
//! ways to move a signal to another domain.

use crate::ir::{Raw, with_builder};
use crate::reg::{Clock, RegSpec, Reset, new_reg};
use crate::signal::{Signal, constant};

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
/// until [`sync2`] or [`sync_release`] moves it into one, only `!` works on an `Async` signal.
#[derive(Clone, Copy, Debug)]
pub struct Async;

/// Two-flop synchroniser into `B`. Both flops get `(* ASYNC_REG = "TRUE" *)`.
/// 1-bit only: syncing bits of a bus separately can tear the value.
pub fn sync2<A, B: Domain>(spec: &RegSpec<B>, s: Signal<1, A>) -> Signal<1, B> {
    let s0 = Signal::<1, B>::from_raw(new_reg(spec, 1, true)).named("sync_0");
    let s1 = Signal::<1, B>::from_raw(new_reg(spec, 1, true)).named("sync_1");
    chain(s.0, s0, s1)
}

/// Make the raw reset `rst` safe for [`RegSpec::async_reset`] in `clk`'s domain.
///
/// The result rises with `rst`, even while the clock is stopped, and falls on the second
/// rising clock edge after `rst` falls. Use one per clock. Invert an active-low pin
/// with `sync_release(clk, !rst_n)`.
///
/// For resets only. The result can rise right at a clock edge, so use [`sync2`] for data.
///
/// Exclude the path from `rst` to these two flops from timing analysis. koel writes no
/// constraint for it.
pub fn sync_release<A, D: Domain>(clk: Clock<D>, rst: Signal<1, A>) -> Reset<D> {
    let spec = RegSpec::new(clk).async_reset(Signal::from_raw(rst.0));
    let flop = |name| {
        let q = Signal::<1, D>::from_raw(new_reg(&spec, 1, true));
        q.named(name).reset_to(1)
    };
    let zero: Signal<1, D> = constant(0);
    chain(zero.0, flop("rst_sync_0"), flop("rst_sync_1"))
}

/// Connect two new flops in a row: `d` to `s0` to `s1`. Returns `s1`.
fn chain<D>(d: Raw, s0: Signal<1, D>, s1: Signal<1, D>) -> Signal<1, D> {
    with_builder(|b| {
        let d = b.own(d);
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
