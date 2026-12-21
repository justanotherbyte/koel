# Koel – Design hardware in Rust

Koel is an embedded hardware description language for Rust. Write digital circuits as Rust functions, simulate them with Icarus Verilog or Verilator, and emit Verilog or SystemVerilog. This is the hardware design library at [koel.viswa.space](https://koel.viswa.space/).

Koel is in alpha. APIs may change between releases and the documentation is incomplete. Check the [source repository](https://github.com/justanotherbyte/koel) for current examples.

## Build your first circuit

Use Rust 1.89 or newer and add Koel to your Cargo project.

```sh
cargo add koel --git https://github.com/justanotherbyte/koel
```

This module adds two four-bit signals. Widening both inputs to five bits preserves the carry.

```rust
use koel::prelude::*;

#[koel::module]
fn adder(a: Signal<4>, b: Signal<4>) -> Signal<5> {
    a.zext::<5>() + b.zext::<5>()
}

fn main() {
    print!("{}", koel::hdl::verilog::emit(&adder::circuit()));
}
```

## Explore Koel

- [Getting started](https://koel.viswa.space/docs/getting-started.md) walks through building and testing an adder.
- [Signals](https://koel.viswa.space/docs/signals.md) explains bit widths, arithmetic and selection.
- [Clock domains](https://koel.viswa.space/docs/domains.md) covers typed clocks and synchronizers.
- [Simulation](https://koel.viswa.space/docs/simulation.md) shows how to drive inputs and check outputs in Rust.
- [Formal verification harnesses](https://github.com/justanotherbyte/koel/blob/main/koel/tests/formal.rs) demonstrate proofs, bounded checks and cover properties.
- [Module examples](https://github.com/justanotherbyte/koel/tree/main/koel/examples) include memory, a traffic light and a systolic array.

Browse the [book](https://koel.viswa.space/docs/), [Markdown index](https://koel.viswa.space/llms.txt) or [complete documentation](https://koel.viswa.space/llms-full.txt).
