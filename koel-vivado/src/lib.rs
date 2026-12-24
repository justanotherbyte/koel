//! Vivado pin constraints for koel.
//!
//! ```
//! use koel::prelude::*;
//! use koel_vivado::{Lvcmos33, Pin};
//!
//! #[koel::module]
//! fn invert(a: Signal<1>) -> Signal<1> {
//!     !a
//! }
//!
//! #[koel::pins(invert)]
//! struct Board {
//!     a: Pin<"D9", Lvcmos33>,
//!     out: Pin<"H5", Lvcmos33>,
//! }
//!
//! let constraints = koel_vivado::emit::<Board>();
//! assert!(constraints.contains("set_property PACKAGE_PIN D9 [get_ports {a}]"));
//! ```

use std::fmt::Display;
use std::marker::PhantomData;

#[cfg(doctest)]
mod compile_fail;

use koel::pins::{Location, Pad, Pads, PinMap, SinglePin, Value, pads};

/// Marks pin maps made of this crate's [`Pin`].
pub struct Vivado;

/// A package pin: its location, I/O standard and settings.
///
/// The settings are one [`Setting`], or a tuple of two to four.
///
/// Inside `#[koel::pins]`, write the location as a string: `Pin<"D9", Lvcmos33>`.
/// koel doesn't check that the device has that pin or accepts the standard.
pub struct Pin<const LOCATION: u128, S, O = ()>(PhantomData<(S, O)>);

impl<const L: u128, S: IoStandard, O: Settings> SinglePin for Pin<L, S, O> {
    type Vendor = Vivado;
    const PAD: Pad = Pad {
        location: Location::<L>::NAME,
        standard: S::NAME,
        settings: O::LIST,
    };
}

impl<const L: u128, S: IoStandard, O: Settings> PinMap for Pin<L, S, O> {
    type Vendor = Vivado;
    const PADS: Pads = Pads::Port(&[<Self as SinglePin>::PAD]);
}

/// An I/O standard. Implement it on an empty struct to add one.
pub trait IoStandard {
    /// The name Vivado uses.
    const NAME: &'static str;
}

macro_rules! standards {
    ($($ty:ident = $name:literal,)*) => {$(
        #[doc = concat!("`", $name, "`")]
        pub struct $ty;
        impl IoStandard for $ty {
            const NAME: &'static str = $name;
        }
    )*};
}
standards! {
    Lvcmos33 = "LVCMOS33",
    Lvcmos25 = "LVCMOS25",
    Lvcmos18 = "LVCMOS18",
    Lvcmos15 = "LVCMOS15",
    Lvcmos12 = "LVCMOS12",
    Lvttl = "LVTTL",
}

/// One more assignment on a pin. Implement it on an empty struct to add one.
pub trait Setting {
    /// The Vivado name and value.
    const PAIR: (&'static str, Value);
}

/// Turn on the internal pull-up.
pub struct PullUp;
impl Setting for PullUp {
    const PAIR: (&'static str, Value) = ("PULLUP", Value::Text("true"));
}

/// Turn on the internal pull-down.
pub struct PullDown;
impl Setting for PullDown {
    const PAIR: (&'static str, Value) = ("PULLDOWN", Value::Text("true"));
}

/// Output drive strength in milliamps.
pub struct Drive<const MA: u32>;
impl<const MA: u32> Setting for Drive<MA> {
    const PAIR: (&'static str, Value) = ("DRIVE", Value::Number(MA, ""));
}

/// No settings `()`, one [`Setting`], or a tuple of two to four.
pub trait Settings {
    const LIST: &'static [(&'static str, Value)];
}

impl<T: Setting> Settings for T {
    const LIST: &'static [(&'static str, Value)] = &[T::PAIR];
}

macro_rules! impl_settings {
    ($(($($s:ident),*))*) => {$(
        impl<$($s: Setting),*> Settings for ($($s,)*) {
            const LIST: &'static [(&'static str, Value)] = &[$($s::PAIR),*];
        }
    )*};
}
impl_settings!(()(A, B)(A, B, C)(A, B, C, D));

/// The pin map as XDC commands.
pub fn emit<P: PinMap<Vendor = Vivado>>() -> String {
    let mut out = String::new();
    for (port, pad) in pads::<P>() {
        let mut set = |key: &str, value: &dyn Display| {
            out += &format!("set_property {key} {value} [get_ports {{{port}}}]\n");
        };
        set("PACKAGE_PIN", &pad.location);
        set("IOSTANDARD", &pad.standard);
        for (key, value) in pad.settings {
            set(key, value);
        }
    }
    out
}
