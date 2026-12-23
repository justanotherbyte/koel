# Getting started

Koel needs Rust 1.89 or newer (edition 2024). To follow the examples in this book, add Koel from GitHub.

```sh
cargo new blinky
cd blinky
cargo add koel --git https://github.com/justanotherbyte/koel
```

## A first module

Replace `src/main.rs` with a 4-bit adder:

```rust
use koel::hdl::{HDLTransformer, Output, Verilog};
use koel::prelude::*;

#[koel::module]
fn adder(a: Signal<4>, b: Signal<4>) -> (Signal<4>, Signal<1>) {
    let wide: Signal<5> = a.zext() + b.zext();
    let sum = wide.bits(3, 0);
    let carry = wide.bit(4);
    (sum, carry)
}

fn main() -> std::io::Result<()> {
    Verilog.write(&[adder::circuit()], Output::File("adder.v".as_ref()))
}
```

`#[koel::module]` keeps `adder` as a function and adds `adder::circuit()`, which runs the function once and returns the checked `Circuit`.

Run the project from its root directory.

```sh
cargo run
```

This creates or replaces `adder.v` in the current directory. The `HDLTransformer` trait provides `write`, which takes a slice of circuits and a destination. Here the slice contains just the adder. See [Verilog output](verilog.md) for writing multiple modules or generating SystemVerilog.

Open `adder.v` to see the two inputs and both outputs.

```verilog
{{#include ../../koel/tests/snapshots/examples__adder_verilog.snap:5:}}
```

## Test it in Rust

`Dut` runs the circuit on a Verilog simulator. Install Icarus Verilog (`apt install iverilog`, `brew install icarus-verilog`), then add a test:

```rust
#[koel::test(adder)]
fn adds(dut: &mut Dut<Icarus>) {
    dut.set("a", 9);
    dut.set("b", 8);
    dut.eval();
    assert_eq!(dut.get("sum"), 1);
    assert_eq!(dut.get("carry"), 1);
}
```

`cargo test` runs it like any other Rust test.

## Next

- [Modules](modules.md) explains how ports get their names.
- [Registers and clocks](registers.md) adds state.
