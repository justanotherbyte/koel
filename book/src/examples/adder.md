# Adder

> [!WARNING]
> These docs haven't been written yet. Expect them to be incomplete and likely incorrect.

A 4-bit adder with carry out, checked against Rust arithmetic for all 256 input pairs.

```sh
cargo run --example adder
```

## Source

```rust
{{#include ../../../koel/examples/adder.rs}}
```

Both inputs are zero-extended to 5 bits so the sum keeps its carry. `wide.bits(3, 0)` takes the low four bits; Rust infers `Signal<4>` from the return type.

## Verilog

```verilog
{{#include ../../../koel/tests/snapshots/examples__adder_verilog.snap:5:}}
```
