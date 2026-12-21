# koel

> [!WARNING]
> These docs haven't been written yet. Expect them to be incomplete and likely incorrect.

koel is a Rust library for describing hardware. You write a Rust function that takes and returns `Signal`s. Running it builds a circuit graph. koel checks the graph, then prints it as Verilog or steps it in a simulator.

```rust
use koel::prelude::*;

#[koel::module]
pub fn counter(clk: Clock, rst: Reset, en: Signal<1>) -> Signal<8> {
    let spec = RegSpec::new(clk).reset(rst);
    reg_fb(&spec, |q: Signal<8>| q + 1).enable(en)
}

fn main() {
    print!("{}", koel::hdl::verilog::emit(&counter::circuit()));
}
```

> [!WARNING]
> koel is an alpha MVP. The API changes in every release until it settles.

## What you get

- **Widths in the type.** `Signal<8>` is an 8-bit value. Adding a `Signal<8>` to a `Signal<4>` does not compile.
- **Rust as the generator.** Loops, functions, closures and constants are plain Rust. They run once, at elaboration, and leave hardware behind.
- **Checks before output.** Width mismatches, combinational loops, unassigned registers and duplicate ports panic with a `koel:` message that names the signal.
- **Clock domains in the type.** `Signal<8, Eth>` carries eight bits in the [Eth clock domain](domains.md). Rust rejects arithmetic that mixes domains.
- **Single drivers.** You can borrow a wire to read it repeatedly. Assigning it consumes the wire, so a second assignment fails to compile.
- **Formal verification.** Write assertions and assumptions alongside the logic in Rust. Koel emits BTOR2 for rIC3 to prove properties or find counterexample traces. See the [FIFO example](https://github.com/justanotherbyte/koel/blob/main/koel/examples/fifo.rs).
- **Simulation and Verilog output.** `koel::hdl::verilog::emit(&circuit)` prints one Verilog-2001 module. `Dut` runs the same Verilog on Icarus Verilog or Verilator, so tests are ordinary `#[test]` functions.

## Current limits

- One circuit prints as one flat Verilog module. Calling a module inside another inlines it.
- Arithmetic is unsigned, except `sext`.

## Reading this book

Start with [Getting started](getting-started.md). The guide then covers one concept per chapter. The examples chapters walk through the programs in [`koel/examples`](https://github.com/justanotherbyte/koel/tree/main/koel/examples).
