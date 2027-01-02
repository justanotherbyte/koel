//! Interfaces: structs of signals that a module exposes as separate ports.

use crate::ir::Raw;
use crate::signal::{Signal, output};

/// A group of ports. Implement only with `#[derive(Interface)]`.
///
/// Unlike a [`Bundle`](crate::Bundle), the fields are separate wires, not one
/// value: each may sit in its own domain, and `reg` and `mux` do not accept it.
/// A module that returns an interface gets one output port per field.
/// A module parameter `bus` of this type gets one input port per field, named
/// `bus_field`, or an inout port if the field is an [`Inout`](crate::Inout) (the derive also implements [`Port`](crate::Port)).
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be a module output",
    note = "return a `Signal`, a tuple of them, or a struct with `#[derive(Interface)]`"
)]
pub trait Interface: crate::pins::Shaped {
    /// Drive one output port per signal. `prefix` is the port name the
    /// caller gave, or empty for a bare module return.
    #[doc(hidden)]
    fn output_ports(self, prefix: &str);
    /// Build `Self` from one leaf per signal, in field order. `leaf` gets the name of
    /// the port `output_ports` drives, which is empty for a bare signal, and the width.
    #[doc(hidden)]
    fn from_leaves(prefix: &str, leaf: &mut dyn FnMut(&str, usize) -> Raw) -> Self;
}

impl<const W: usize, D> Interface for Signal<W, D> {
    fn output_ports(self, prefix: &str) {
        output(or_out(prefix), self);
    }
    fn from_leaves(prefix: &str, leaf: &mut dyn FnMut(&str, usize) -> Raw) -> Self {
        Signal::from_raw(leaf(prefix, W))
    }
}

/// The text between `prefix` and `field` in a port name: `bus_d`, `led`, or `out_0`,
/// where the field of a bare tuple struct needs `out` to be a valid identifier.
/// Returns only that text because the pin check runs in a constant, which can't allocate.
pub(crate) const fn joint(prefix: &str, field: &str) -> &'static str {
    if !prefix.is_empty() {
        "_"
    } else if !field.is_empty() && field.as_bytes()[0].is_ascii_digit() {
        "out_"
    } else {
        ""
    }
}

/// A bare `Signal` return is the port `out`.
pub(crate) const fn or_out(name: &str) -> &str {
    if name.is_empty() { "out" } else { name }
}

/// The name of port `field` inside `prefix`, which is empty for a bare module return.
pub fn port_name(prefix: &str, field: &str) -> String {
    format!("{prefix}{}{field}", joint(prefix, field))
}
