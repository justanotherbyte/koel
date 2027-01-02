//! Code that must not compile. Each doctest checks only that compilation fails,
//! with the error code where rustc gives one. Message text is not checked.

/// ```compile_fail,E0369
/// use koel::prelude::*;
///
/// fn main() {
///     Circuit::build("t", || {
///         let pin: Signal<1, Async> = input("pin");
///         let _bad = pin & pin;
///     });
/// }
/// ```
pub struct AsyncWithoutSync;

/// ```compile_fail,E0277
/// use koel::prelude::*;
///
/// #[derive(Domain)]
/// struct Slow;
///
/// fn main() {
///     Circuit::build("t", || {
///         let x: Signal<8> = input("x");
///         let idx: Signal<3, Slow> = input("idx");
///         let _bad = x.bit(idx);
///     });
/// }
/// ```
pub struct BitIndexDomain;

/// ```compile_fail,E0277
/// use koel::prelude::*;
///
/// #[derive(Domain)]
/// struct Slow;
///
/// #[koel::module]
/// fn compare(a: Signal<8>, b: Signal<8, Slow>) -> Signal<1> {
///     a < b
/// }
///
/// fn main() {}
/// ```
pub struct ComparisonDomain;

/// ```compile_fail,E0308
/// use koel::prelude::*;
///
/// #[koel::module]
/// fn select(a: Signal<8>) -> Signal<8> {
///     if a == 0 { a + 1 } else { a }
/// }
///
/// fn main() {}
/// ```
pub struct ComparisonIf;

/// ```compile_fail,E0277
/// use koel::prelude::*;
///
/// #[koel::module]
/// fn compare(a: Signal<8>, b: Signal<4>) -> Signal<1> {
///     a == b
/// }
///
/// fn main() {}
/// ```
pub struct ComparisonWidth;

/// ```compile_fail,E0308
/// use koel::prelude::*;
///
/// #[koel::module]
/// fn low(w: Signal<16>) -> Signal<8> {
///     let x: Signal<8> = w.bits(8, 0);
///     x
/// }
///
/// fn main() {}
/// ```
pub struct BitsWidth;

/// ```compile_fail,E0277
/// use koel::prelude::*;
///
/// #[koel::module]
/// fn low(w: Signal<16>) -> Signal<1> {
///     w.bits(0, 7) == 0
/// }
///
/// fn main() {}
/// ```
pub struct BitsReversed;

/// ```compile_fail,E0308
/// use koel::prelude::*;
///
/// #[derive(Domain)]
/// struct Slow;
///
/// fn main() {
///     Circuit::build("t", || {
///         let a: Signal<4> = input("a");
///         let b: Signal<4, Slow> = input("b");
///         let _bad: Signal<8> = cat! { a, b };
///     });
/// }
/// ```
pub struct CatDomain;

/// ```compile_fail,E0277
/// use koel::prelude::*;
///
/// #[derive(Domain)]
/// struct Eth;
///
/// fn main() {
///     Circuit::build("t", || {
///         let rx_valid: Signal<1, Eth> = input("rx_valid");
///         let en: Signal<1, Sys> = input("en");
///         let _bad = rx_valid & en;
///     });
/// }
/// ```
pub struct CrossDomainOp;

/// ```compile_fail,E0382
/// use koel::prelude::*;
///
/// fn main() {
///     let mem = Mem::<8, 4>::new(input("clk"));
///     mem.write(input("we"), input("addr"), input("data"));
///     mem.write(input("we2"), input("addr2"), input("data2"));
/// }
/// ```
pub struct MemWriteTwice;

/// ```compile_fail,E0382
/// use koel::prelude::*;
///
/// #[derive(Interface, Clone, Copy)]
/// struct Lane {
///     data: Signal<4>,
/// }
///
/// fn main() {
///     Circuit::build("t", || {
///         let wires = Wires::<Lane>::new();
///         let lane = Lane { data: input("data") };
///         wires.assign(lane);
///         wires.assign(lane);
///     });
/// }
/// ```
pub struct WiresAssignedTwice;

/// ```compile_fail
/// use koel::prelude::*;
///
/// #[koel::module]
/// fn half_adder(a: Signal<1>, b: Signal<1>) -> (Signal<1>, Signal<1>) {
///     let carry = a & b;
///     (a ^ b, carry)
/// }
///
/// fn main() {}
/// ```
pub struct OutputExpression;

/// ```compile_fail
/// use koel::prelude::*;
///
/// fn both(a: Signal<1>) -> (Signal<1>, Signal<1>) {
///     (a, !a)
/// }
///
/// #[koel::module]
/// fn wrapper(a: Signal<1>) -> (Signal<1>, Signal<1>) {
///     both(a)
/// }
///
/// fn main() {}
/// ```
pub struct OutputNotTuple;

/// ```compile_fail
/// use koel::prelude::*;
///
/// #[koel::module]
/// fn pick<const SWAP: bool>(a: Signal<1>, b: Signal<1>) -> (Signal<1>, Signal<1>) {
///     let x = a;
///     let y = b;
///     if SWAP {
///         return (y, x);
///     }
///     (x, y)
/// }
///
/// fn main() {}
/// ```
pub struct OutputReturnMismatch;

/// ```compile_fail,E0277
/// use koel::prelude::*;
///
/// #[derive(Domain)]
/// struct Eth;
///
/// #[derive(Bundle)]
/// struct State<D> {
///     count: Signal<8, D>,
/// }
///
/// fn main() {
///     Circuit::build("t", || {
///         let sys: RegSpec<Sys> = RegSpec::new(input("clk"));
///         let _s = reg_fb(&sys, |s: State<Eth>| s);
///     });
/// }
/// ```
pub struct RegFbWrongDomain;

/// ```compile_fail,E0382
/// use koel::prelude::*;
///
/// fn consume<D: Domain>(_s: Stream<8, D>) {}
///
/// fn main() {
///     Circuit::build("t", || {
///         let bytes = Stream::<8, Sys> { valid: input("v"), data: input("d") };
///         consume(bytes);
///         consume(bytes);
///     });
/// }
/// ```
pub struct StreamUsedTwice;

/// ```compile_fail,E0308
/// use koel::prelude::*;
///
/// #[derive(Domain)]
/// struct Slow;
///
/// fn consume<D: Domain>(_spec: &RegSpec<D>, _s: Stream<8, D>) {}
///
/// fn main() {
///     Circuit::build("t", || {
///         let slow: RegSpec<Slow> = RegSpec::new(input("slow_clk"));
///         let bytes = Stream::<8, Sys> { valid: input("v"), data: input("d") };
///         consume(&slow, bytes);
///     });
/// }
/// ```
pub struct StreamWrongDomain;

/// ```compile_fail,E0277
/// use koel::prelude::*;
///
/// struct Pins {
///     lo: Signal<1>,
/// }
///
/// #[koel::module]
/// fn top(a: Signal<1>) -> Pins {
///     Pins { lo: a }
/// }
///
/// fn main() {}
/// ```
pub struct StructOutputNeedsDerive;

/// ```compile_fail,E0277
/// use koel::prelude::*;
///
/// #[derive(Domain)]
/// struct Eth;
///
/// #[derive(Interface)]
/// struct Mixed {
///     fast: Signal<1, Eth>,
///     slow: Signal<1>,
/// }
///
/// fn main() {
///     Circuit::build("t", || {
///         let sys: RegSpec<Sys> = RegSpec::new(input("clk"));
///         let _s = reg_fb(&sys, |s: Mixed| s);
///     });
/// }
/// ```
pub struct InterfaceNotRegistered;

/// ```compile_fail,E0277
/// use koel::prelude::*;
///
/// #[derive(Interface)]
/// struct ClkIn {
///     clk: Clock,
/// }
///
/// #[koel::module]
/// fn top(c: ClkIn) -> ClkIn {
///     c
/// }
///
/// fn main() {}
/// ```
pub struct ClockInterfaceNotOutput;

/// An extern module's output clock has its own domain, apart from the input clock's.
///
/// ```compile_fail,E0308
/// use koel::prelude::*;
///
/// #[derive(Domain)]
/// struct Half;
///
/// koel::extern_module! {
///     mod pll {
///         files: ["tests/pll.v"],
///         module: "pll",
///         clocks: [clk_in, clk_half],
///     }
/// }
///
/// fn top(clk: Clock, rst: Reset) -> Signal<4, Half> {
///     let pll = pll::instance(clk, pll::Inputs { rst });
///     let half: Clock<Half> = pll.clk_half;
///     reg(&RegSpec::new(half), pll.count)
/// }
///
/// fn main() {}
/// ```
pub struct ExternOutputClockHasItsOwnDomain;

/// ```compile_fail,E0080
/// use koel::prelude::*;
///
/// #[koel::module]
/// fn pick(op: Signal<2>, a: Signal<8>) -> Signal<8> {
///     select!(op { 0 => a, 1 => a + 1, 1 => a + 2, _ => 0 })
/// }
///
/// fn main() {
///     pick::circuit();
/// }
/// ```
pub struct SelectDuplicateKey;

/// ```compile_fail,E0080
/// use koel::prelude::*;
///
/// #[koel::module]
/// fn pick(op: Signal<2>, a: Signal<8>) -> Signal<8> {
///     select!(op { 0 => a, 4 => a + 1, _ => 0 })
/// }
///
/// fn main() {
///     pick::circuit();
/// }
/// ```
pub struct SelectKeyTooWide;

/// ```compile_fail
/// use koel::prelude::*;
///
/// fn pick(a: Signal<1>, b: Signal<1>, x: Signal<8>) -> Signal<8> {
///     when! { a => x, b => 0 }
/// }
/// ```
pub struct WhenWithoutDefault;

/// ```compile_fail
/// use koel::prelude::*;
///
/// fn pick(a: Signal<1>, b: Signal<1>, x: Signal<8>) -> Signal<8> {
///     when! { a => x, _ => 0, b => 1 }
/// }
/// ```
pub struct WhenArmAfterDefault;

/// ```compile_fail,E0080
/// use koel::prelude::*;
///
/// #[derive(Enum)]
/// enum State { A, B, C }
///
/// #[koel::module]
/// fn is_a(s: Signal<1>) -> Signal<1> {
///     s == State::A
/// }
///
/// fn main() {
///     is_a::circuit();
/// }
/// ```
pub struct EnumTooWide;

/// ```compile_fail,E0080
/// use koel::prelude::*;
///
/// #[derive(Enum)]
/// enum Bad { A = -1 }
///
/// fn main() {
///     let _ = Bad::WIDTH;
/// }
/// ```
pub struct EnumNegative;

/// ```compile_fail
/// use koel::prelude::*;
///
/// #[derive(Enum)]
/// enum Cmd { Nop, Write(u8) }
///
/// fn main() {}
/// ```
pub struct EnumPayload;

/// Two modes would silently keep only the last one.
/// ```compile_fail
/// use koel::prelude::*;
///
/// #[koel::module]
/// fn id(a: Signal<1>) -> Signal<1> {
///     a
/// }
///
/// #[koel::formal(id, prove, cover = 6)]
/// fn two_modes() {}
/// ```
pub struct FormalTwoModes;

/// ```compile_fail,E0277
/// use koel::prelude::*;
///
/// struct Button(Signal<1>);
///
/// impl koel::Port for Button {
///     fn input(name: &str) -> Self {
///         Button(koel::input(name))
///     }
/// }
///
/// fn main() {}
/// ```
pub struct PortByHand;

/// ```compile_fail,E0382
/// use koel::prelude::*;
///
/// #[koel::module]
/// fn twice(en: Signal<1>, pin: Inout<1>) {
///     pin.drive(en, 0);
///     pin.drive(en, 1);
/// }
///
/// fn main() {}
/// ```
pub struct InoutDrivenTwice;

/// ```compile_fail,E0080
/// use koel::prelude::*;
///
/// #[koel::module]
/// fn nothing(a: Signal<1>) {
///     let _ = a;
/// }
///
/// fn main() {
///     nothing::circuit();
/// }
/// ```
pub struct ModuleWithoutOutputs;
