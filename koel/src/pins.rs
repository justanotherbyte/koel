//! Pin maps: which package pin each port bit goes to.
//!
//! [`#[koel::pins(module)]`](macro@crate::pins) checks a struct of pins against a module's
//! ports while the crate compiles. A vendor crate such as `koel-vivado` supplies the `Pin`
//! type and prints the constraints. To support another tool, implement [`SinglePin`] and
//! [`PinMap`] for its `Pin` and format what [`pads`] returns.

use std::fmt;

use crate::ir::Op;
use crate::{Circuit, Signal};

/// The ports a type expands to.
#[derive(Clone, Copy)]
pub enum Shape {
    /// One port of this width.
    Leaf(usize),
    Group(&'static [(&'static str, Shape)]),
}

#[doc(hidden)]
/// Keeps the port types closed: only koel and `derive(Interface)` implement it.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a koel port type",
    note = "use `Clock`, `Reset`, `Signal`, `Inout`, or a `#[derive(Interface)]` struct of them"
)]
pub trait Shaped {
    const SHAPE: Shape;
    /// Whether any port in it is an `Inout`.
    const HAS_INOUT: bool = false;
}

impl<const W: usize, D, K> Shaped for Signal<W, D, K> {
    const SHAPE: Shape = Shape::Leaf(W);
}

/// The value of a vendor setting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Value {
    Text(&'static str),
    /// A number and its unit, which may be empty.
    Number(u32, &'static str),
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Text(s) => f.write_str(s),
            Value::Number(n, unit) => write!(f, "{n}{unit}"),
        }
    }
}

/// One package pin and its settings, in the vendor's own names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pad {
    pub location: &'static str,
    pub standard: &'static str,
    pub settings: &'static [(&'static str, Value)],
}

/// The pads of a [`PinMap`].
#[derive(Clone, Copy, Debug)]
pub enum Pads {
    /// The bits of one port, bit 0 first.
    Port(&'static [Pad]),
    Group(&'static [(&'static str, Pads)]),
}

/// A vendor's `Pin` type.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a pin with a valid standard and settings"
)]
pub trait SinglePin {
    type Vendor;
    const PAD: Pad;
}

/// A pin, a tuple of up to 64 pins, or a `#[koel::pins]` struct.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a pin map",
    note = "use a `Pin`, a tuple of them with bit 0 first, or a `#[koel::pins]` struct"
)]
pub trait PinMap {
    type Vendor;
    const PADS: Pads;
}

// shortcut: a port wider than 64 bits can't be pinned; add names to the list if one needs it.
macro_rules! impl_bus {
    () => {};
    ($first:ident $($rest:ident)*) => {
        impl<$first: SinglePin, $($rest: SinglePin<Vendor = $first::Vendor>),*> PinMap
            for ($first, $($rest,)*)
        {
            type Vendor = $first::Vendor;
            const PADS: Pads = Pads::Port(&[$first::PAD, $($rest::PAD),*]);
        }
        impl_bus!($($rest)*);
    };
}
impl_bus!(
    A0 A1 A2 A3 A4 A5 A6 A7 A8 A9 A10 A11 A12 A13 A14 A15
    B0 B1 B2 B3 B4 B5 B6 B7 B8 B9 B10 B11 B12 B13 B14 B15
    C0 C1 C2 C3 C4 C5 C6 C7 C8 C9 C10 C11 C12 C13 C14 C15
    E0 E1 E2 E3 E4 E5 E6 E7 E8 E9 E10 E11 E12 E13 E14 E15
);

/// Pack a pin location into a const generic, because stable Rust has no `&str` ones.
/// `#[koel::pins]` calls this for every string in a type, so `Pin<"E3">` works.
pub const fn loc(s: &str) -> u128 {
    let bytes = s.as_bytes();
    assert!(
        !bytes.is_empty() && bytes.len() <= 16,
        "koel: a pin location must have 1 to 16 characters"
    );
    let (mut i, mut packed) = (0, 0);
    while i < bytes.len() {
        assert!(
            bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_',
            "koel: a pin location can only have letters, digits and `_`"
        );
        packed = packed << 8 | bytes[i] as u128;
        i += 1;
    }
    packed
}

/// Turns a location packed by [`loc`] back into text.
pub struct Location<const L: u128>;

impl<const L: u128> Location<L> {
    const BYTES: [u8; 16] = L.to_be_bytes();
    pub const NAME: &'static str = {
        let (_, used) = Self::BYTES.split_at(L.leading_zeros() as usize / 8);
        match std::str::from_utf8(used) {
            Ok(s) => s,
            Err(_) => panic!("koel: a pin location must come from `loc`"),
        }
    };
}

/// Every port bit and its pad, such as `("led[0]", pad)`. A one-bit port has no index.
pub fn pads<P: PinMap>() -> Vec<(String, Pad)> {
    fn collect(pads: Pads, name: &str, out: &mut Vec<(String, Pad)>) {
        match pads {
            Pads::Port([pad]) => out.push((name.to_owned(), *pad)),
            Pads::Port(bits) => {
                out.extend(
                    (0..)
                        .zip(bits)
                        .map(|(i, pad)| (format!("{name}[{i}]"), *pad)),
                );
            }
            Pads::Group(fields) => {
                for (field, pads) in fields {
                    let prefix = (!name.is_empty()).then_some(name);
                    collect(*pads, &crate::interface::port_name(prefix, field), out);
                }
            }
        }
    }
    let mut out = Vec::new();
    collect(P::PADS, "", &mut out);
    out
}

/// Panics if the module body declared a port, such as with `input()`. [`check`] can't see
/// those, so the constraints would leave them out.
#[doc(hidden)]
pub fn check_circuit<P: PinMap>(circuit: &Circuit) {
    let pads = pads::<P>();
    for node in &circuit.nodes {
        if let Op::Input(port) | Op::Inout(port) | Op::Output(port) = &node.op {
            assert!(
                pads.iter()
                    .any(|(bit, _)| bit.split('[').next() == Some(port)),
                "koel: port `{port}` has no pin because the body of `{}`, or of a module it \
                 calls, declares it. Make it a parameter or a return value",
                circuit.name
            );
        }
    }
}

type Ports<'a> = &'a [(&'static str, Shape)];
type Pins<'a> = &'a [(&'static str, Pads)];

/// Panics unless every port bit has exactly one pin. `#[koel::pins(module)]` runs this
/// in a constant, so the panic is a compile error.
pub const fn check(ports: Ports, pins: Pads) {
    let Pads::Group(pins) = pins else {
        panic!("koel: a pin map must be a struct");
    };
    check_ports(ports, Text::EMPTY, pins);
    check_pins(pins, Text::EMPTY, ports, pins);
}

const fn check_ports(ports: Ports, prefix: Text, pins: Pins) {
    let mut i = 0;
    while i < ports.len() {
        let name = prefix.port(ports[i].0);
        match ports[i].1 {
            Shape::Group(fields) => check_ports(fields, name, pins),
            Shape::Leaf(width) => {
                let name = name.or_out();
                let (entries, bits) = count_pins(pins, Text::EMPTY, &name);
                let port = Text::EMPTY.add("koel: port `").add(name.as_str());
                if entries == 0 {
                    panic!("{}", port.add("` has no pin").as_str());
                }
                if entries > 1 {
                    panic!("{}", port.add("` is in the pin map twice").as_str());
                }
                if bits != width {
                    let port = port.add("` has width ").number(width);
                    panic!("{}", port.add(" but ").number(bits).add(" pin(s)").as_str());
                }
            }
        }
        i += 1;
    }
}

const fn check_pins(pins: Pins, prefix: Text, ports: Ports, all: Pins) {
    let mut i = 0;
    while i < pins.len() {
        let name = prefix.port(pins[i].0);
        match pins[i].1 {
            Pads::Group(fields) => check_pins(fields, name, ports, all),
            Pads::Port(bits) => {
                if !has_port(ports, Text::EMPTY, &name) {
                    let msg = Text::EMPTY.add("koel: the module has no port `");
                    panic!("{}", msg.add(name.as_str()).add("`").as_str());
                }
                let mut bit = 0;
                while bit < bits.len() {
                    let location = bits[bit].location;
                    if count_uses(all, location) > 1 {
                        let msg = Text::EMPTY.add("koel: pin `").add(location);
                        panic!("{}", msg.add("` is used twice").as_str());
                    }
                    bit += 1;
                }
            }
        }
        i += 1;
    }
}

/// How many entries name the port `want`, and how many pins they hold.
const fn count_pins(pins: Pins, prefix: Text, want: &Text) -> (usize, usize) {
    let (mut i, mut entries, mut bits) = (0, 0, 0);
    while i < pins.len() {
        let name = prefix.port(pins[i].0);
        let (e, b) = match pins[i].1 {
            Pads::Group(fields) => count_pins(fields, name, want),
            Pads::Port(pads) if same(name.as_str(), want.as_str()) => (1, pads.len()),
            Pads::Port(_) => (0, 0),
        };
        entries += e;
        bits += b;
        i += 1;
    }
    (entries, bits)
}

const fn has_port(ports: Ports, prefix: Text, want: &Text) -> bool {
    let mut i = 0;
    while i < ports.len() {
        let name = prefix.port(ports[i].0);
        let found = match ports[i].1 {
            Shape::Group(fields) => has_port(fields, name, want),
            Shape::Leaf(_) => same(name.or_out().as_str(), want.as_str()),
        };
        if found {
            return true;
        }
        i += 1;
    }
    false
}

const fn count_uses(pins: Pins, location: &str) -> usize {
    let (mut i, mut uses) = (0, 0);
    while i < pins.len() {
        match pins[i].1 {
            Pads::Group(fields) => uses += count_uses(fields, location),
            Pads::Port(bits) => {
                let mut bit = 0;
                while bit < bits.len() {
                    uses += same(bits[bit].location, location) as usize;
                    bit += 1;
                }
            }
        }
        i += 1;
    }
    uses
}

const fn same(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

/// A string that constants can build, since they can't allocate.
#[derive(Clone, Copy)]
struct Text {
    bytes: [u8; 256],
    len: usize,
}

impl Text {
    const EMPTY: Text = Text {
        bytes: [0; 256],
        len: 0,
    };

    const fn add(mut self, s: &str) -> Text {
        let s = s.as_bytes();
        assert!(
            self.len + s.len() <= self.bytes.len(),
            "koel: a port name is too long for a pin map"
        );
        let mut i = 0;
        while i < s.len() {
            self.bytes[self.len] = s[i];
            self.len += 1;
            i += 1;
        }
        self
    }

    const fn number(self, n: usize) -> Text {
        let text = if n >= 10 { self.number(n / 10) } else { self };
        text.add("0123456789".split_at(n % 10).1.split_at(1).0)
    }

    /// The name of port `field` inside `self`, by the rules of `Interface::output_ports`.
    const fn port(self, field: &str) -> Text {
        if self.len > 0 {
            self.add("_").add(field)
        } else if !field.is_empty() && field.as_bytes()[0].is_ascii_digit() {
            self.add("out_").add(field)
        } else {
            self.add(field)
        }
    }

    /// A bare `Signal` return is the port `out`.
    const fn or_out(self) -> Text {
        if self.len == 0 { self.add("out") } else { self }
    }

    const fn as_str(&self) -> &str {
        match std::str::from_utf8(self.bytes.split_at(self.len).0) {
            Ok(s) => s,
            Err(_) => unreachable!(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn pad(location: &'static str) -> Pad {
        Pad {
            location,
            standard: "",
            settings: &[],
        }
    }
    const A1: Pad = pad("A1");
    const A2: Pad = pad("A2");
    const A3: Pad = pad("A3");
    const A4: Pad = pad("A4");
    const PORTS: Ports = &[
        ("clk", Shape::Leaf(1)),
        ("", Shape::Group(&[("led", Shape::Leaf(2))])),
    ];
    const CLK: (&str, Pads) = ("clk", Pads::Port(&[A1]));
    const LED: (&str, Pads) = ("led", Pads::Port(&[A2, A3]));

    #[test]
    fn complete_map_passes() {
        check(PORTS, Pads::Group(&[CLK, LED]));
    }

    #[test]
    #[should_panic(expected = "koel: port `led` has no pin")]
    fn missing_port() {
        check(PORTS, Pads::Group(&[CLK]));
    }

    #[test]
    #[should_panic(expected = "koel: port `led` has width 2 but 1 pin(s)")]
    fn wrong_width() {
        check(PORTS, Pads::Group(&[CLK, ("led", Pads::Port(&[A2]))]));
    }

    #[test]
    #[should_panic(expected = "koel: the module has no port `leds`")]
    fn unknown_port() {
        check(PORTS, Pads::Group(&[CLK, LED, ("leds", Pads::Port(&[A4]))]));
    }

    #[test]
    #[should_panic(expected = "koel: pin `A1` is used twice")]
    fn duplicate_pin() {
        check(PORTS, Pads::Group(&[CLK, ("led", Pads::Port(&[A2, A1]))]));
    }

    #[test]
    #[should_panic(expected = "koel: port `bus_d` is in the pin map twice")]
    fn port_named_twice() {
        check(
            &[("bus", Shape::Group(&[("d", Shape::Leaf(1))]))],
            Pads::Group(&[
                ("bus", Pads::Group(&[("d", Pads::Port(&[A1]))])),
                ("bus_d", Pads::Port(&[A2])),
            ]),
        );
    }

    #[test]
    fn locations_round_trip() {
        assert_eq!(Location::<{ loc("E3") }>::NAME, "E3");
        assert_eq!(
            Location::<{ loc("PIN_AB12_1234567") }>::NAME,
            "PIN_AB12_1234567"
        );
    }
}
