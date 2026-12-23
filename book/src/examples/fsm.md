# Traffic light

A three-state machine. The light stays red until `go` is high, then shows green for one cycle, yellow for one, and returns to red.

```sh
cargo run --example fsm
```

## Write the design to a file

The command above runs the repository’s simulation. To save the RTL from your own project, use this `src/main.rs`. Running `cargo run` checks the design with Icarus Verilog and writes `fsm.v`.

```rust
{{#include ../../../koel/examples/fsm.rs:1:46}}

fn main() -> std::io::Result<()> {
    use koel::hdl::{HDLTransformer, Output, Verilog};

    check();
    Verilog.write(&[fsm::circuit()], Output::File("fsm.v".as_ref()))
}
```

`#[derive(Enum)]` gives each light a state encoding and sets `Light::WIDTH` for the register. The `select!` macro chooses the next state from the current value `s`. Only the red state checks `go`. The fallback arm `_ => s` holds any unused encoding.

## Verilog

```verilog
{{#include ../../../koel/tests/snapshots/examples__fsm_verilog.snap:5:}}
```
