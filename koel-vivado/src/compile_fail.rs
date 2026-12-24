//! Pin maps that must not compile. koel's unit tests check the message texts.

/// ```compile_fail,E0080
/// use koel::prelude::*;
/// use koel_vivado::{Lvcmos33, Pin};
///
/// #[koel::module]
/// fn double(a: Signal<2>) -> Signal<2> {
///     a + a
/// }
///
/// #[koel::pins(double)]
/// struct Board {
///     a: (Pin<"A1", Lvcmos33>, Pin<"A2", Lvcmos33>),
///     out: Pin<"A3", Lvcmos33>,
/// }
///
/// fn main() {}
/// ```
pub struct WrongWidth;

/// ```compile_fail,E0271
/// #[koel::pins]
/// struct Board {
///     a: koel_quartus::Pin<"PIN_A8", koel_quartus::Lvttl33>,
/// }
///
/// fn main() {
///     koel_vivado::emit::<Board>();
/// }
/// ```
pub struct QuartusPins;
