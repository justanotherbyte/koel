//! Quartus pin constraints for koel.
//!
//! ```
//! use koel::prelude::*;
//! use koel_quartus::{Lvttl33, Pin};
//!
//! #[koel::module]
//! fn invert(a: Signal<1>) -> Signal<1> {
//!     !a
//! }
//!
//! #[koel::pins(invert)]
//! struct Board {
//!     a: Pin<"PIN_C10", Lvttl33>,
//!     out: Pin<"PIN_A8", Lvttl33>,
//! }
//!
//! let constraints = koel_quartus::emit::<Board>();
//! assert!(constraints.contains("set_location_assignment PIN_C10 -to a"));
//! ```

use std::fmt::Display;
use std::marker::PhantomData;

use koel::pins::{Location, Pad, Pads, PinMap, SinglePin, Value, pads};

/// Marks pin maps made of this crate's [`Pin`].
pub struct Quartus;

/// A package pin: its location, I/O standard and settings.
///
/// The settings are one [`Setting`], or a tuple of two to four.
///
/// Inside `#[koel::pins]`, write the location as a string: `Pin<"PIN_C10", Lvttl33>`.
/// koel doesn't check that the device has that pin or accepts the standard.
pub struct Pin<const LOCATION: u128, S, O = ()>(PhantomData<(S, O)>);

impl<const L: u128, S: IoStandard, O: Settings> SinglePin for Pin<L, S, O> {
    type Vendor = Quartus;
    const PAD: Pad = Pad {
        location: Location::<L>::NAME,
        standard: S::NAME,
        settings: O::LIST,
    };
}

impl<const L: u128, S: IoStandard, O: Settings> PinMap for Pin<L, S, O> {
    type Vendor = Quartus;
    const PADS: Pads = Pads::Port(&[<Self as SinglePin>::PAD]);
}

/// An I/O standard. Implement it on an empty struct to add one.
pub trait IoStandard {
    /// The name Quartus uses.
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
    Lvttl33 = "3.3-V LVTTL",
    Lvcmos33 = "3.3-V LVCMOS",
    Lvcmos25 = "2.5 V",
    Lvcmos18 = "1.8 V",
    Lvcmos15 = "1.5 V",
    Lvcmos12 = "1.2 V",
}

/// One more assignment on a pin. Implement it on an empty struct to add one.
pub trait Setting {
    /// The Quartus name and value.
    const PAIR: (&'static str, Value);
}

/// Turn on the internal weak pull-up.
pub struct PullUp;
impl Setting for PullUp {
    const PAIR: (&'static str, Value) = ("WEAK_PULL_UP_RESISTOR", Value::Text("ON"));
}

/// Output drive strength in milliamps.
pub struct Drive<const MA: u32>;
impl<const MA: u32> Setting for Drive<MA> {
    const PAIR: (&'static str, Value) = ("CURRENT_STRENGTH_NEW", Value::Number(MA, "MA"));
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

/// The pin map as QSF assignments.
pub fn emit<P: PinMap<Vendor = Quartus>>() -> String {
    let mut out = String::new();
    for (port, pad) in pads::<P>() {
        out += &format!("set_location_assignment {} -to {port}\n", pad.location);
        let mut set = |key: &str, value: &dyn Display| {
            out += &format!("set_instance_assignment -name {key} \"{value}\" -to {port}\n");
        };
        set("IO_STANDARD", &pad.standard);
        for (key, value) in pad.settings {
            set(key, value);
        }
    }
    out
}
