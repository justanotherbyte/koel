# Modules

> [!WARNING]
> These docs haven't been written yet. Expect them to be incomplete and likely incorrect.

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

Every instance gets the module name `full_adder`. The domain doesn't appear in the Verilog, so `circuit::<Sys>()` and `circuit::<Eth>()` print the same module.

## Names inside the module

The macro names every `let` binding that holds a `Signal`. `let wide = a.zext() + b.zext();` becomes `wire [4:0] wide` in Verilog. Unnamed intermediate nodes print as `_t0`, `_t1`, and so on.

Name a node explicitly with `.named("x")`:

```rust
let x = (a ^ b).named("parity_in");
```

## Calling a module from another module

Inside elaboration, `adder(a, b)` is a normal function call. It builds the adder's logic into the current circuit. There is no module hierarchy in the output: the Verilog is one flat module.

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
