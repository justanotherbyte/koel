# Counter

An 8-bit counter with enable and synchronous reset. The test resets it, counts 300 cycles through the wrap at 256, then checks it holds when enable drops.

```sh
cargo run --example counter
```

## Write the design to a file

The command above runs the repository’s simulation. To save the RTL from your own project, use this `src/main.rs`. Running `cargo run` checks the design with Icarus Verilog and writes `counter.v`.

```rust
{{#include ../../../koel/examples/counter.rs:1:26}}

fn main() -> std::io::Result<()> {
    use koel::hdl::{HDLTransformer, Output, Verilog};

    check();
    Verilog.write(&[counter::circuit()], Output::File("counter.v".as_ref()))
}
```

`reg_fb` hands the register's output `q` to the closure, and the closure returns `q + 1`. `.enable(en)` holds the count while `en` is low.

## Verilog

```verilog
{{#include ../../../koel/tests/snapshots/examples__counter_verilog.snap:5:}}
```
