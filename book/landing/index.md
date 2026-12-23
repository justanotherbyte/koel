# Koel – Design hardware in Rust

Koel is a hardware description language (HDL) embedded in Rust for register-transfer level (RTL) design and formal verification. Write digital circuits as Rust functions, simulate them with Icarus Verilog or Verilator, and emit Verilog or SystemVerilog. This is the hardware design library at [koel.viswa.space](https://koel.viswa.space/).

Koel is in alpha. APIs may change between releases and the documentation is incomplete. Check the [source repository](https://github.com/justanotherbyte/koel) for current examples.

## How Rust checks the circuit

- **Single drivers.** Reading a `Wire` with `q()` borrows it. Calling `assign` takes ownership, so Rust rejects a second driver.
- **Typed widths and clock domains.** In `Signal<8, Eth>`, `8` is the bit width and `Eth` identifies the clock domain. Adding signals of different widths requires explicit resizing. Rust rejects direct arithmetic across clock domains.
- **Elaboration checks.** When Rust functions build the circuit graph, Koel detects invalid bit slices, unassigned registers and combinational loops.

## Build your first circuit

Use Rust 1.89 or newer and add Koel to your Cargo project.

```sh
cargo add koel --git https://github.com/justanotherbyte/koel
```

This module adds two four-bit signals. Widening both inputs to five bits preserves the carry.

```rust
use koel::hdl::{HDLTransformer, Output, Verilog};
use koel::prelude::*;

#[koel::module]
fn adder(a: Signal<4>, b: Signal<4>) -> Signal<5> {
    a.zext::<5>() + b.zext::<5>()
}

fn main() -> std::io::Result<()> {
    Verilog.write(&[adder::circuit()], Output::File("adder.v".as_ref()))
}
```

Run `cargo run` to write `adder.v` in the current directory.

## Formal verification with BTOR2 and rIC3

Developers and coding agents can read the logic and its properties in the same Rust module. Koel translates the circuit and properties into BTOR2 for the rIC3 model checker. A proof establishes that an assertion holds under the stated assumptions. A counterexample trace shows the inputs and states that violate it.

For example, the [four-entry FIFO](https://github.com/justanotherbyte/koel/blob/main/koel/examples/fifo.rs) assumes no pushes when full and no pops when empty. It asserts that the count never exceeds four. With `rIC3` on your `PATH`, run the proof from the Koel repository root:

```sh
cargo test -p koel --test formal fifo_proves -- --exact
```

## Explore Koel

- [Getting started](https://koel.viswa.space/docs/getting-started.md) walks through building and testing an adder.
- [Signals](https://koel.viswa.space/docs/signals.md) explains bit widths, arithmetic and selection.
- [Clock domains](https://koel.viswa.space/docs/domains.md) covers typed clocks and synchronizers.
- [Simulation](https://koel.viswa.space/docs/simulation.md) shows how to drive inputs and check outputs in Rust.
- [Formal verification harnesses](https://github.com/justanotherbyte/koel/blob/main/koel/tests/formal.rs) demonstrate proofs, bounded checks and cover properties.
- [Module examples](https://github.com/justanotherbyte/koel/tree/main/koel/examples) include memory, a traffic light and a systolic array.

Browse the [book](https://koel.viswa.space/docs/), [Markdown index](https://koel.viswa.space/llms.txt) or [complete documentation](https://koel.viswa.space/llms-full.txt).
