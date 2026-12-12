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

Each parameter becomes an input port named after the parameter. A parameter can be a `Signal<W>`, a `Clock` or a `Reset`.

The return value becomes the outputs:

| Return | Output ports |
|---|---|
| `Signal<W>` | `out` |
| Tuple ending in `(sum, carry)` | `sum`, `carry` |
| Any other tuple | `out_0`, `out_1`, ... |

To name tuple outputs yourself, list them in the attribute:

```rust
#[koel::module(outputs(lo, hi))]
fn split(x: Signal<8>) -> (Signal<4>, Signal<4>) {
    (x.bits(3, 0), x.bits(7, 4))
}
```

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
