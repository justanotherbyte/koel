# Modules

A module is a Rust function marked `#[koel::module]`:

```rust
#[koel::module]
pub fn counter(clk: Clock, rst: Reset, en: Signal<1>) -> Signal<8> {
    // ...
}
```

The macro keeps the function and adds a struct with the same name. `counter::circuit()` runs the function inside a fresh circuit and returns the checked [`Circuit`](https://github.com/justanotherbyte/koel/blob/main/koel/src/circuit.rs).

## Ports

Each parameter becomes an input port named after the parameter. Use `Clock` for a clock input and `Signal<W>` for data. A one-bit reset port can be written as `Signal` or `Reset`.

The return value becomes the outputs:

| Return | Output ports |
|---|---|
| `Signal<W>` | `out` |
| Tuple ending in `(sum, carry)` | `sum`, `carry` |
| `#[derive(Interface)]` struct | one per field |

A tuple output needs a name. If an element is an expression, or the function doesn't end in a tuple, the macro rejects it:

```text
error: koel: output 0 is an expression, not a name; bind it with `let` first, or name the outputs with `#[koel::module(outputs(..))]`
  |
6 |     (a ^ b, carry)
  |      ^^^^^
```

An early `return (x, y)` must use the same names as the tail, in the same order.

To name tuple outputs yourself, list them in the attribute. Then the tuple can hold any expressions:

```rust
#[koel::module(outputs(lo, hi))]
fn split(x: Signal<8>) -> (Signal<4>, Signal<4>) {
    (x.bits(3, 0), x.bits(7, 4))
}
```

## Struct outputs

Return a `#[derive(Interface)]` struct to give each field its own port:

```rust
#[derive(Interface)]
struct Pins<D = Sys> {
    tx: Signal<1, D>,
    led: Signal<1, D>,
}

#[koel::module]
fn top(clk: Clock, rst: Reset) -> Pins {
    // ...
}
```

This gives ports `tx` and `led`. The `D = Sys` default lets `-> Pins` mean `Pins<Sys>`. A generic module writes `-> Pins<D>`.

A nested struct field gives `outer_inner`. A struct inside a tuple, or named with `outputs(name)`, takes that name as a prefix. In a tail `(uart, ok)`, `uart: Pins` gives `uart_tx` and `uart_led`.

The fields can be in different domains. Name each one's domain on the field:

```rust
#[derive(Interface)]
struct Out {
    eth_led: Signal<1, Eth>,
    sys_led: Signal<1, Sys>,
}
```

An interface is a set of separate wires, not one value, so `reg` and `mux` reject it. For a struct that registers or muxes as one value in one domain, use `#[derive(Bundle)]`. A struct can derive both.

An interface also works as a parameter. Each field becomes an input port named `param_field`:

```rust
#[koel::module]
fn echo(bus: Pins) -> Pins {
    bus
}
```

This gives inputs `bus_tx` and `bus_led`, and outputs `tx` and `led`. An input interface may hold a `Clock` field. An output one may not, the same as `output()`.

## Inout ports

An `Inout<W>` parameter becomes an `inout` port. `q()` reads the pin. `drive(en, value)` drives it while `en` is 1 and releases it otherwise:

```rust
#[koel::module]
fn open_drain(clk: Clock, low: Signal<1>, sda: Inout<1, Async>) -> Signal<1> {
    let level = sync2(&RegSpec::new(clk), sda.q());
    sda.drive(low, 0);
    level
}
```

```verilog
assign sda = low ? _t0 : 1'bz;
```

The second parameter is the domain of `q()`. A pin with no clock, such as I2C SDA, is `Async`, so its value must go through `sync2`.

`drive` takes the port by value, so driving it twice is a compile error. Call `q()` first if you need both. A port that you never drive stays released.

To let another module or an extern cell drive the pin, pass the port on:

```rust
stretch(clk, rst, pads.scl);
let level = iobuf::instance(iobuf::Inputs { I: data, T: !en, IO: pads.sda }).O;
```

A pin reads back what you drive, so logic from `q()` to `en` or `value` needs a register on the way. Without one, elaboration panics with a combinational loop.

An `Inout` can be a field of an interface parameter. It can't be part of the return value. A module with an `Inout` may return nothing.

## Generic modules

A module can be generic over domains and const parameters. The generics move to `circuit`:

```rust
#[koel::module]
fn full_adder<D: Domain>(a: Signal<1, D>, b: Signal<1, D>, cin: Signal<1, D>) -> (Signal<1, D>, Signal<1, D>) {
    let axb = a ^ b;
    let sum = axb ^ cin;
    let cout = (a & b) | (axb & cin);
    (sum, cout)
}

let c = full_adder::circuit::<Sys>();
let mut dut = Dut::<Icarus>::open(&c)?;
```

`circuit()` always names the module `full_adder`. The domain doesn't appear in the Verilog, so `circuit::<Sys>()` and `circuit::<Eth>()` print the same module.

## Names inside the module

The macro names every `let` binding that holds a `Signal`. `let wide = a.zext() + b.zext();` becomes `wire [4:0] wide` in Verilog. Unnamed intermediate nodes print as `_t0`, `_t1`, and so on.

Name a node explicitly with `.named("x")`:

```rust
let x = (a ^ b).named("parity_in");
```

## Calling a module from another module

Inside elaboration, `adder(a, b)` is a normal function call. What it builds depends on how you elaborate the top module.

`top::circuit()` builds the adder's logic into the current circuit, so the Verilog is one flat module. Use it for simulation and formal checks.

`top::modules()` returns one `Circuit` per `#[koel::module]`, children first. Each call becomes an instance:

```rust
#[koel::module]
fn inc(a: Signal<4>) -> Signal<4> {
    a + 1
}

#[koel::module]
fn twice(x: Signal<4>) -> Signal<4> {
    let y = inc(x);
    inc(y)
}

let modules = twice::modules(); // inc, twice
```

```verilog
{{#include ../../koel/tests/snapshots/modules__repeated_module_is_defined_once_and_instantiated_twice.snap:5:}}
```

A module with const generics gets its arguments as a suffix, so `fifo::<8>` is named `fifo_8`. A module that calls `fifo::<8>` but has no const generics of its own keeps its plain name. Functions without `#[koel::module]` stay inline.

A port that a submodule declares with `input()` or `output()` is passed up to the top module. With `modules()`, every module on the way needs that name free, or elaboration panics with `duplicate port name`.

Finish configuring a register inside the module that creates it. With `modules()` a call returns an output port, so `.enable(en)` or `.reset_to(1)` on the result panics.

If a type parameter changes the logic, two versions of a module share one name and `write` returns an error. Use a const parameter for anything that changes the logic.

See [Write one file per module](verilog.md#write-one-file-per-module) to save the result.

## Without the macro

`Circuit::build` takes a name and a closure. Declare ports with `input` and `output`:

```rust
use koel::prelude::*;

let c = Circuit::build("inverter", || {
    let a: Signal<4> = input("a");
    output("y", !a);
});
```

`input` infers the port type from the annotation, so `let clk: Clock = input("clk");` declares a clock.
