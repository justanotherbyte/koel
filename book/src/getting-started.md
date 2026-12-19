# Getting started

> [!WARNING]
> These docs haven't been written yet. Expect them to be incomplete and likely incorrect.

koel needs Rust 1.89 or newer (edition 2024). It is not on crates.io yet, so add it from git:

```sh
cargo new blinky
cd blinky
cargo add koel --git https://github.com/justanotherbyte/koel
```

## A first module

Replace `src/main.rs` with a 4-bit adder:

```rust
use koel::prelude::*;

#[koel::module]
fn adder(a: Signal<4>, b: Signal<4>) -> (Signal<4>, Signal<1>) {
    let wide: Signal<5> = a.zext() + b.zext();
    let sum = wide.bits(3, 0);
    let carry = wide.bit(4);
    (sum, carry)
}

fn main() {
    let c = adder::circuit();
    print!("{}", koel::hdl::verilog::emit(&c));
}
```

`#[koel::module]` keeps `adder` as a function and adds `adder::circuit()`, which runs the function once and returns the checked `Circuit`.

Run it:

```sh
cargo run
```

It prints a Verilog module with inputs `a` and `b` and outputs `sum` and `carry`:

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
