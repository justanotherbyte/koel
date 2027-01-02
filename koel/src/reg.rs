use std::marker::PhantomData;

use crate::bits::{Bits, IntoBits};
use crate::bundle::{Bundle, leaves};
use crate::domain::{Domain, Sys};
use crate::interface::Interface;
use crate::ir::{Builder, Op, Raw, with_builder};
use crate::signal::{Port, Signal, node};

#[doc(hidden)]
pub enum ClockKind {}

/// Clock input for domain `D`. Registers trigger on its rising edge.
///
/// ```compile_fail
/// use koel::prelude::*;
/// let clk: Clock = input("clk");
/// let _ = !clk;
/// ```
pub type Clock<D = Sys> = Signal<1, D, ClockKind>;

/// A one-bit signal used as an active-high reset in domain `D`. [`RegSpec::reset`] and
/// [`RegSpec::async_reset`] pick how registers react to it.
///
/// ```compile_fail
/// use koel::prelude::*;
/// let rst: Reset = input("rst");
/// let _ = RegSpec::new(rst);
/// ```
pub type Reset<D = Sys> = Signal<1, D>;

impl<D: Domain> Port for Clock<D> {
    fn input(name: &str) -> Self {
        Self::input_node(name)
    }
    fn connect(&self, name: &str, out: &mut Vec<(String, Raw)>) {
        out.push((name.into(), self.0));
    }
}

/// Clock and optional reset shared by a group of registers in domain `D`.
#[derive(Debug)]
pub struct RegSpec<D = Sys> {
    clock: Raw,
    reset: Option<Raw>,
    async_reset: bool,
    _d: PhantomData<fn() -> D>,
}

impl<D> Clone for RegSpec<D> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<D> Copy for RegSpec<D> {}

const BOTH_RESETS: &str = "koel: a RegSpec takes either `reset` or `async_reset`, not both";

impl<D: Domain> RegSpec<D> {
    pub fn new(clk: Clock<D>) -> Self {
        RegSpec {
            clock: clk.0,
            reset: None,
            async_reset: false,
            _d: PhantomData,
        }
    }

    /// Load the reset value on rising clock edges when `rst` is high.
    /// Use `.reset(!rst_n)` for an active-low input.
    ///
    /// The reset must belong to the clock's domain.
    /// ```compile_fail,E0308
    /// use koel::prelude::*;
    /// #[derive(Domain)]
    /// struct Eth;
    /// let clk: Clock<Eth> = input("clk");
    /// let rst: Signal = input("rst");
    /// let _ = RegSpec::new(clk).reset(rst);
    /// ```
    ///
    /// # Panics
    /// Panics if the spec already has an async reset.
    #[track_caller]
    pub fn reset(self, rst: Reset<D>) -> Self {
        assert!(!self.async_reset, "{BOTH_RESETS}");
        RegSpec {
            reset: Some(rst.0),
            ..self
        }
    }

    /// Load the reset value as soon as `rst` goes high, without a clock edge.
    ///
    /// `rst` must fall in step with the clock, so pass a raw pin through
    /// [`sync_release`](crate::sync_release) first. A glitch on `rst` resets the registers, so
    /// elaboration panics if `rst` comes from logic other than `!`.
    ///
    /// The registers' outputs change when `rst` rises, at any point in the clock cycle.
    /// Don't feed them to a memory or a register that `rst` doesn't reset.
    ///
    /// ```
    /// use koel::prelude::*;
    ///
    /// #[koel::module]
    /// fn delay(clk: Clock, rst_n: Signal<1, Async>, d: Signal<8>) -> Signal<8> {
    ///     let rst = sync_release(clk, !rst_n);
    ///     reg(&RegSpec::new(clk).async_reset(rst), d)
    /// }
    ///
    /// let v = koel::hdl::verilog::emit(&delay::circuit());
    /// assert!(v.contains("always @(posedge clk or posedge rst_sync_1)"));
    /// ```
    ///
    /// # Panics
    /// Panics if the spec already has a synchronous reset.
    #[track_caller]
    pub fn async_reset(self, rst: Reset<D>) -> Self {
        assert!(self.reset.is_none() || self.async_reset, "{BOTH_RESETS}");
        RegSpec {
            reset: Some(rst.0),
            async_reset: true,
            ..self
        }
    }
}

impl<D> RegSpec<D> {
    pub(crate) fn parts(&self) -> (Raw, Option<Raw>) {
        (self.clock, self.reset)
    }

    /// The same clock, no reset.
    pub(crate) fn without_reset(&self) -> Self {
        RegSpec {
            reset: None,
            async_reset: false,
            ..*self
        }
    }
}

/// A pending (unassigned) register node of width `w`.
pub(crate) fn new_reg<D>(spec: &RegSpec<D>, w: usize, async_reg: bool) -> Raw {
    with_builder(|b| {
        let clock = b.own(spec.clock);
        let reset = spec.reset.map(|r| b.own(r));
        b.push(
            Op::Reg {
                clock,
                reset,
                async_reset: spec.async_reset,
                reset_value: Bits::zero(w),
                enable: None,
                async_reg,
            },
            &[],
            w,
        )
    })
}

fn reg_op(b: &mut Builder, r: Raw) -> &mut Op {
    let n = b.node_mut(r);
    assert!(
        matches!(n.op, Op::Reg { .. }),
        "koel: `enable`/`reset_to` called on a signal that is not a register"
    );
    &mut n.op
}

fn set_enable(r: Raw, en: Raw) {
    with_builder(|b| {
        let en = b.own(en);
        if let Op::Reg { enable, .. } = reg_op(b, r) {
            *enable = Some(en);
        }
    })
}

#[track_caller]
fn set_reset_value(r: Raw, w: usize, v: impl IntoBits) {
    let v = v.into_bits();
    assert!(
        v.min_width() <= w,
        "koel: reset value {v:#x} needs {} bits, more than the register's {w}",
        v.min_width()
    );
    // Store at the register's width, like `Op::Const`.
    let v = v.zext(w);
    with_builder(|b| {
        if let Op::Reg { reset_value, .. } = reg_op(b, r) {
            *reset_value = v;
        }
    })
}

/// Give a pending Reg/Wire its `d` input.
fn assign(target: Raw, d: Raw) {
    with_builder(|b| {
        let d = b.own(d);
        b.node_mut(target).inputs.push(d);
    })
}

/// A register declared now and assigned later. Dropping it unassigned fails elaboration.
#[derive(Debug)]
#[must_use = "a declared register must be assigned with `.assign(next)`"]
pub struct Reg<const W: usize, D = Sys>(Raw, PhantomData<fn() -> D>);

impl<const W: usize, D: Domain> Reg<W, D> {
    pub fn new(spec: &RegSpec<D>) -> Self {
        Reg(new_reg(spec, W, false), PhantomData)
    }

    /// The register's current value.
    pub fn q(&self) -> Signal<W, D> {
        Signal::from_raw(self.0)
    }

    pub fn enable(self, en: Signal<1, D>) -> Self {
        set_enable(self.0, en.0);
        self
    }

    /// Value loaded while reset is high (default 0). Any width up to `W`.
    #[track_caller]
    pub fn reset_to(self, v: impl IntoBits) -> Self {
        set_reset_value(self.0, W, v);
        self
    }

    pub fn assign(self, next: Signal<W, D>) {
        assign(self.0, next.0)
    }

    /// Assign a next value computed from the register's own output.
    ///
    /// ```
    /// use koel::prelude::*;
    ///
    /// #[koel::module]
    /// fn counter(clk: Clock) -> Signal<8> {
    ///     let count = Reg::<8>::new(&RegSpec::new(clk));
    ///     let q = count.q();
    ///     count.assign_fb(|q| q + 1);
    ///     q
    /// }
    /// # counter::circuit();
    /// ```
    pub fn assign_fb(self, next: impl FnOnce(Signal<W, D>) -> Signal<W, D>) {
        let q = self.q();
        self.assign(next(q))
    }
}

/// A wire declared now and assigned later.
#[derive(Debug)]
#[must_use = "a declared wire must be assigned with `.assign(value)`"]
pub struct Wire<const W: usize, D = Sys>(Raw, PhantomData<fn() -> D>);

impl<const W: usize, D: Domain> Wire<W, D> {
    pub fn new() -> Self {
        Wire(node::<W, D>(Op::Wire, &[]).0, PhantomData)
    }

    pub fn q(&self) -> Signal<W, D> {
        Signal::from_raw(self.0)
    }

    pub fn assign(self, value: Signal<W, D>) {
        assign(self.0, value.0)
    }
}

impl<const W: usize, D: Domain> Default for Wire<W, D> {
    fn default() -> Self {
        Self::new()
    }
}

/// One wire per signal of a `#[derive(Interface)]` struct, all assigned together later.
///
/// Use it to read a module's outputs before you call the module:
///
/// ```
/// use koel::prelude::*;
///
/// #[derive(Interface)]
/// struct Reply {
///     ready: Signal,
///     data: Signal<8>,
/// }
///
/// #[koel::module]
/// fn client(clk: Clock, reply: Reply) -> Signal<8> {
///     reg(&RegSpec::new(clk), reply.data).enable(reply.ready)
/// }
///
/// #[koel::module]
/// fn server(request: Signal<8>) -> Reply {
///     Reply { ready: request.ne(0), data: request + 1 }
/// }
///
/// #[koel::module]
/// fn top(clk: Clock) -> Signal<8> {
///     let reply = Wires::<Reply>::new();
///     let request = client(clk, reply.q());
///     reply.assign(server(request));
///     request
/// }
/// # top::circuit();
/// # top::modules();
/// ```
#[derive(Debug)]
#[must_use = "declared wires must be assigned with `.assign(value)`"]
pub struct Wires<I>(Vec<Raw>, PhantomData<fn() -> I>);

impl<I: Interface + Port> Wires<I> {
    pub fn new() -> Self {
        let mut wires = Vec::new();
        I::from_leaves("", &mut |name, w| {
            let wire = with_builder(|b| {
                let wire = b.push(Op::Wire, &[], w);
                b.node_mut(wire).name = (!name.is_empty()).then(|| name.into());
                wire
            });
            wires.push(wire);
            wire
        });
        Wires(wires, PhantomData)
    }

    pub fn q(&self) -> I {
        let mut wires = self.0.iter();
        I::from_leaves("", &mut |_, _| *wires.next().unwrap())
    }

    pub fn assign(self, value: I) {
        let mut values = Vec::new();
        value.connect("", &mut values);
        for (wire, (_, value)) in self.0.into_iter().zip(values) {
            assign(wire, value);
        }
    }
}

impl<I: Interface + Port> Default for Wires<I> {
    fn default() -> Self {
        Self::new()
    }
}

/// Register `d` (a signal or a bundle). On a single signal, chain `.enable(en)` / `.reset_to(v)`.
pub fn reg<D: Domain, B: Bundle<D>>(spec: &RegSpec<D>, d: B) -> B {
    reg_fb(spec, |_| d)
}

/// Register whose next value is computed from its own output. The state can
/// be one signal or a whole bundle: `reg_fb(&spec, |s: MyState<D>| MyState { .. })`.
pub fn reg_fb<D: Domain, B: Bundle<D>>(spec: &RegSpec<D>, next: impl FnOnce(B) -> B) -> B {
    let q = B::from_leaves(&mut |w| new_reg(spec, w, false));
    let qs = leaves(&q);
    for (q, d) in qs.iter().zip(leaves(&next(q))) {
        assign(*q, d);
    }
    let mut it = qs.into_iter();
    B::from_leaves(&mut |_| it.next().unwrap())
}

impl<const W: usize, D: Domain> Signal<W, D> {
    /// Only valid on a register output (from `reg`/`reg_fb`).
    pub fn enable(self, en: Signal<1, D>) -> Self {
        set_enable(self.0, en.0);
        self
    }

    /// Only valid on a register output (from `reg`/`reg_fb`). Any width up to `W`.
    #[track_caller]
    pub fn reset_to(self, v: impl IntoBits) -> Self {
        set_reset_value(self.0, W, v);
        self
    }
}
