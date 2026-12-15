//! Pick one of many values with an index signal. `select!` is the usual front end.

use std::marker::PhantomData;

use crate::bundle::{Bundle, Operand, leaves};
use crate::domain::Domain;
use crate::ir::{Op, Raw, with_builder};
use crate::signal::Signal;

/// Start a [`Select`] on `sel`. Prefer the `select!` macro, which also rejects
/// duplicate keys at compile time.
///
/// # Examples
///
/// ```
/// use koel::prelude::*;
///
/// #[koel::module]
/// fn alu(op: Signal<2>, a: Signal<8>, b: Signal<8>) -> Signal<8> {
///     select!(op { 0 => a + b, 1 => a - b, _ => a & b })
/// }
///
/// // The macro expands to this builder chain, minus the duplicate-key check.
/// #[koel::module]
/// fn alu2(op: Signal<2>, a: Signal<8>, b: Signal<8>) -> Signal<8> {
///     koel::select(op).on::<0>(a + b).on::<1>(a - b).otherwise(a & b)
/// }
/// # alu::circuit();
/// # alu2::circuit();
/// ```
pub fn select<const S: usize, D: Domain, B: Bundle<D>>(sel: Signal<S, D>) -> Select<S, D, B> {
    Select {
        sel,
        arms: Vec::new(),
        _out: PhantomData,
    }
}

/// `key => value` arms for one index signal, built into a tree of 2:1 muxes.
/// The tree is at most `S` muxes deep, one level per bit of `sel`.
#[must_use = "finish with `otherwise` or `all`, or no hardware is built"]
pub struct Select<const S: usize, D, B> {
    sel: Signal<S, D>,
    arms: Vec<(u64, Vec<Raw>)>,
    _out: PhantomData<B>,
}

impl<const S: usize, D: Domain, B: Bundle<D>> Select<S, D, B> {
    /// Output `value` when `sel == K`. A `K` that doesn't fit in `S` bits fails the build.
    pub fn on<const K: u64>(mut self, value: impl Operand<B>) -> Self {
        const {
            assert!(
                S >= 64 || K < 1 << S,
                "koel: select key doesn't fit in the select signal"
            )
        };
        self.arms.push((K, leaves(&value.into_operand())));
        self
    }

    /// Output `value` for every key without an arm.
    ///
    /// # Panics
    ///
    /// At elaboration, if two arms share a key.
    pub fn otherwise(self, value: impl Operand<B>) -> B {
        let default = leaves(&value.into_operand());
        self.build(Some(&default))
    }

    /// Finish when the arms cover every key.
    ///
    /// # Panics
    ///
    /// At elaboration, if two arms share a key or a key has no arm.
    pub fn all(self) -> B {
        let n = self.arms.len();
        let needed = u32::try_from(S).ok().and_then(|s| 1usize.checked_shl(s));
        assert!(
            needed == Some(n),
            "koel: select over a {S}-bit signal has {n} arms but needs one per value; add the missing keys or `_ => default`"
        );
        self.build(None)
    }

    fn build(mut self, default: Option<&[Raw]>) -> B {
        self.arms.sort_unstable_by_key(|&(k, _)| k);
        if let Some(w) = self.arms.windows(2).find(|w| w[0].0 == w[1].0) {
            panic!("koel: select key {} is listed twice", w[0].0);
        }
        let mut i = 0;
        B::from_leaves(&mut |w| {
            let arms: Vec<(u64, Raw)> = self.arms.iter().map(|(k, v)| (*k, v[i])).collect();
            let r = tree(self.sel, &arms, default.map(|d| d[i]), S, w);
            i += 1;
            r
        })
    }
}

/// Mux tree over the low `n` bits of `sel`. `arms` is sorted, has unique keys,
/// and every key in it agrees on the bits above `n`.
fn tree<const S: usize, D: Domain>(
    sel: Signal<S, D>,
    arms: &[(u64, Raw)],
    default: Option<Raw>,
    n: usize,
    w: usize,
) -> Raw {
    match (n, arms) {
        (_, []) => default.expect("koel: `all` checks that every key has an arm"),
        (0, [(_, v)]) => *v,
        _ => {
            let b = n - 1;
            let split = arms.partition_point(|&(k, _)| b >= 64 || (k >> b) & 1 == 0);
            let lo = tree(sel, &arms[..split], default, b, w);
            let hi = tree(sel, &arms[split..], default, b, w);
            if lo.id == hi.id {
                return lo; // both halves are the same node, so this bit doesn't matter
            }
            let bit = sel.bit(b).0;
            with_builder(|bld| bld.push(Op::Mux, &[bit, hi, lo], w))
        }
    }
}

/// Fails const evaluation if `keys` holds a value twice. `select!` calls this.
#[doc(hidden)]
pub const fn assert_unique_keys(keys: &[u64]) {
    let mut i = 0;
    while i < keys.len() {
        let mut j = i + 1;
        while j < keys.len() {
            assert!(keys[i] != keys[j], "koel: select! lists the same key twice");
            j += 1;
        }
        i += 1;
    }
}
