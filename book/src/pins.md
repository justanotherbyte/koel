# Pin constraints

A pin map says which package pin each port uses. Koel checks it against the module when you compile, then prints it for Vivado or Quartus.

Add the crate for your tool next to `koel`.

| Tool | Crate | Output |
|---|---|---|
| Vivado | `koel-vivado` | XDC |
| Quartus | `koel-quartus` | QSF |

## Map a module

```rust
use koel::prelude::*;
use koel_vivado::{Drive, Lvcmos33, Pin, PullDown};

#[derive(Interface)]
struct Leds<const N: usize> {
    led: Signal<N>,
}

#[koel::module]
fn blink<const N: usize>(clk: Clock, rst: Reset) -> Leds<N> {
    let spec = RegSpec::new(clk).reset(rst);
    let led = reg_fb(&spec, |q: Signal<N>| q + 1);
    Leds { led }
}

#[koel::pins(blink::<2>)]
struct Board {
    clk: Pin<"E3", Lvcmos33>,
    rst: Pin<"D9", Lvcmos33, PullDown>,
    led: (Pin<"H5", Lvcmos33>, Pin<"J5", Lvcmos33, Drive<8>>),
}
```

Each field has the name of a port. For a port wider than one bit, use a tuple with bit 0 first. A tuple holds up to 64 pins.

The third parameter of `Pin` is a setting. For two to four settings, use a tuple such as `(Drive<8>, PullUp)`.

## Write the files

```rust
use koel::hdl::{HDLTransformer, Output, Verilog};

fn main() -> std::io::Result<()> {
    Verilog.write(&[Board::circuit()], Output::File("blink.v".as_ref()))?;
    std::fs::write("blink.xdc", koel_vivado::emit::<Board>())
}
```

`Board::circuit()` is `blink::circuit::<2>()`. Use it so that the Verilog has the same generics as the pin map.

## What the build checks

The build stops at the first of these mistakes.

```text
koel: port `rst` has no pin
koel: port `led` has width 2 but 1 pin(s)
koel: port `led` is in the pin map twice
koel: the module has no port `leds`
koel: pin `H5` is used twice
```

The build can't see a port that the module body declares with `input()` or `output()`. `Board::circuit()` and `Board::modules()` panic if there is one. Make it a parameter or a return value.

Passing a map of Quartus pins to `koel_vivado::emit` is a type error.

Koel doesn't know your FPGA. The vendor tool reports a pin that the package lacks, or a standard that the pin doesn't support.

## Nested ports

A struct marked with a bare `#[koel::pins]` groups pins. The names follow the same rule as [struct outputs](modules.md#struct-outputs), so `uart: UartPins` with a field `tx` maps the port `uart_tx`.

```rust
#[koel::pins]
struct UartPins {
    tx: Pin<"D10", Lvcmos33>,
}
```

## Shorten a long map

An alias can fix the standard. It takes the location as a `u128`, which is how Koel stores the string.

```rust
type Io<const L: u128> = Pin<L, Lvcmos33>;

#[koel::pins(blink::<2>)]
struct Board {
    clk: Io<"E3">,
    rst: Io<"D9">,
    led: (Io<"H5">, Io<"J5">),
}
```

The string form only works inside a `#[koel::pins]` struct.

## Add a standard or setting

Use the name that the vendor tool expects.

```rust
use koel::pins::Value;
use koel_vivado::{IoStandard, Setting};

struct Sstl135;
impl IoStandard for Sstl135 {
    const NAME: &'static str = "SSTL135";
}

struct FastSlew;
impl Setting for FastSlew {
    const PAIR: (&'static str, Value) = ("SLEW", Value::Text("FAST"));
}
```

## What is left out

Pin maps don't set clock periods. Add `create_clock` yourself, in the XDC file for Vivado or an SDC file for Quartus, or the tool can't check timing against your clock.
