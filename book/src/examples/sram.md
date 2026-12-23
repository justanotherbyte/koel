# Using existing Verilog

Suppose you have a 16 × 8 RAM in Verilog and need 32 words. Keep the RAM as it is. Instantiate it twice, use the high address bit to enable one bank, and select the corresponding output.

Run this recipe from the repository root. You’ll need Yosys at Rust compile time and Icarus Verilog for the simulation.

```sh
cargo run --example sram
```

## Read the module’s timing contract

```verilog
{{#include ../../../koel/examples/sync_ram.v}}
```

An enabled rising edge either writes a word or updates `dout`. A disabled bank holds its previous output. The registered read determines where we need a register in the wrapper.

## Import the ports

```rust
{{#include ../../../koel/examples/sram.rs:3:12}}
```

The file path is relative to the crate’s `Cargo.toml`. The macro uses Yosys to read the named module and generates a Rust interface from its ports. Listing `clk` in `clocks` lets you pass a Koel `Clock` separately from the data and control inputs.

For your own module, change the source files, module name and clock list, then use the port names from your RTL in the generated `Inputs` struct.

## Align the bank select with the response

```rust
{{#include ../../../koel/examples/sram.rs:14:39}}
```

Consider consecutive reads of addresses 15 and 16. As soon as you present 16, `addr.bit(4)` selects bank 1. The response to 15 is still on bank 0. Selecting with the live address would switch away from the word you wanted. Registering the bank bit delays the selection by exactly the RAM’s read latency.

The [test](https://github.com/justanotherbyte/koel/blob/main/koel/examples/sram.rs) writes a distinct value to every address and reads each one back after a clock edge. To isolate a bank-selection bug, alternate reads of 15 and 16 and inspect the output after each edge.

## Supply the implementation

Koel’s simulator uses the declared Verilog source. The emitted wrapper contains two `sync_ram` instances. Include the module definition in your downstream build, or supply the matching memory cell from your synthesis library. The BTOR2 backend cannot check an external instance, so use simulation to exercise this boundary.
