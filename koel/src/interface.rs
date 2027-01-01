//! Interfaces: structs of signals that a module exposes as separate ports.

use crate::signal::{Signal, output};
use crate::submodule::Submodule;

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
    /// caller gave, or `None` for a bare module return.
    #[doc(hidden)]
    fn output_ports(self, prefix: Option<&str>);
    /// Read back the ports `output_ports` drives, from an instance of the module.
    #[doc(hidden)]
    fn from_submodule(prefix: Option<&str>, instance: &Submodule) -> Self;
}

impl<const W: usize, D> Interface for Signal<W, D> {
    fn output_ports(self, prefix: Option<&str>) {
        output(prefix.unwrap_or("out"), self);
    }
    fn from_submodule(prefix: Option<&str>, instance: &Submodule) -> Self {
        Signal::from_raw(instance.output(prefix, W))
    }
}

/// `prefix_field`, or `field` alone when there is no prefix.
pub fn port_name(prefix: Option<&str>, field: &str) -> String {
    match prefix {
        Some(p) => format!("{p}_{field}"),
        None => field.to_owned(),
    }
}
