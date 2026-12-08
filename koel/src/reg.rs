use crate::ir::{Builder, Op, Raw, with_builder};
use crate::signal::{Port, Signal, node};

/// Clock input. Registers trigger on its rising edge.
#[derive(Clone, Copy, Debug)]
pub struct Clock(Signal<1>);

/// Synchronous, active-high reset input.
#[derive(Clone, Copy, Debug)]
pub struct Reset(Signal<1>);

impl Port for Clock {
    fn input(name: &str) -> Self {
        Clock(Signal::input(name))
    }
}

impl Port for Reset {
    fn input(name: &str) -> Self {
        Reset(Signal::input(name))
    }
}

/// Clock and optional reset shared by a group of registers.
#[derive(Clone, Copy, Debug)]
pub struct RegSpec {
    clock: Raw,
    reset: Option<Raw>,
}

impl RegSpec {
    pub fn new(clk: Clock) -> Self {
        RegSpec { clock: clk.0.0, reset: None }
    }

    pub fn reset(self, rst: Reset) -> Self {
        RegSpec { reset: Some(rst.0.0), ..self }
    }
}

fn reg_op(b: &mut Builder, r: Raw) -> &mut Op {
    let n = b.node_mut(r);
    assert!(matches!(n.op, Op::Reg { .. }), "koel: `enable`/`reset_to` called on a signal that is not a register");
    &mut n.op
}

fn set_enable(r: Raw, en: Signal<1>) {
    with_builder(|b| {
        let en = b.own(en.0);
        if let Op::Reg { enable, .. } = reg_op(b, r) {
            *enable = Some(en);
        }
    })
}

fn set_reset_value(r: Raw, v: u64) {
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
pub struct Reg<const W: usize>(Raw);

impl<const W: usize> Reg<W> {
    pub fn new(spec: &RegSpec) -> Self {
        Reg(with_builder(|b| {
            let clock = b.own(spec.clock);
            let reset = spec.reset.map(|r| b.own(r));
            b.push(Op::Reg { clock, reset, reset_value: 0, enable: None }, &[], W)
        }))
    }

    /// The register's current value.
    pub fn q(&self) -> Signal<W> {
        Signal(self.0)
    }

    pub fn enable(self, en: Signal<1>) -> Self {
        set_enable(self.0, en);
        self
    }

    /// Value loaded while reset is high (default 0).
    pub fn reset_to(self, v: u64) -> Self {
        set_reset_value(self.0, v);
        self
    }

    pub fn assign(self, next: Signal<W>) {
        assign(self.0, next.0)
    }
}

/// A wire declared now and assigned later.
#[derive(Debug)]
#[must_use = "a declared wire must be assigned with `.assign(value)`"]
pub struct Wire<const W: usize>(Raw);

impl<const W: usize> Wire<W> {
    pub fn new() -> Self {
        Wire(node::<W>(Op::Wire, &[]).0)
    }

    pub fn q(&self) -> Signal<W> {
        Signal(self.0)
    }

    pub fn assign(self, value: Signal<W>) {
        assign(self.0, value.0)
    }
}

impl<const W: usize> Default for Wire<W> {
    fn default() -> Self {
        Self::new()
    }
}

/// Register `d`. Chain `.enable(en)` / `.reset_to(v)` on the result.
pub fn reg<const W: usize>(spec: &RegSpec, d: Signal<W>) -> Signal<W> {
    reg_fb(spec, |_| d)
}

/// Register whose next value is computed from its own output `q`.
pub fn reg_fb<const W: usize>(spec: &RegSpec, next: impl FnOnce(Signal<W>) -> Signal<W>) -> Signal<W> {
    let r = Reg::<W>::new(spec);
    let q = r.q();
    r.assign(next(q));
    q
}

impl<const W: usize> Signal<W> {
    /// Only valid on a register output (from `reg`/`reg_fb`).
    pub fn enable(self, en: Signal<1>) -> Self {
        set_enable(self.0, en);
        self
    }

    /// Only valid on a register output (from `reg`/`reg_fb`).
    pub fn reset_to(self, v: u64) -> Self {
        set_reset_value(self.0, v);
        self
    }
}
