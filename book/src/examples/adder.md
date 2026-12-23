# Adder

A 4-bit adder with carry out, checked against Rust arithmetic for all 256 input pairs.

```sh
cargo run --example adder
```

## Write the design to a file

The command above runs the repository’s simulation. To save the RTL from your own project, use this `src/main.rs`. Running `cargo run` checks the design with Icarus Verilog and writes `adder.v`.

```rust
{{#include ../../../koel/examples/adder.rs:1:23}}

fn main() -> std::io::Result<()> {
    use koel::hdl::{HDLTransformer, Output, Verilog};

    check();
    Verilog.write(&[adder::circuit()], Output::File("adder.v".as_ref()))
}
```

Both inputs are zero-extended to 5 bits so the sum keeps its carry. `wide.bits(3, 0)` takes the low four bits; Rust infers `Signal<4>` from the return type.

## Verilog

```verilog
{{#include ../../../koel/tests/snapshots/examples__adder_verilog.snap:5:}}
```
