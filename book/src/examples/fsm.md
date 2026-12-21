# Traffic light

> [!WARNING]
> These docs haven't been written yet. Expect them to be incomplete and likely incorrect.

A three-state machine. The light stays red until `go` is high, then shows green for one cycle, yellow for one, and returns to red.

```sh
cargo run --example fsm
```

## Source

```rust
{{#include ../../../koel/examples/fsm.rs}}
```

`#[derive(Enum)]` gives each light a state encoding and sets `Light::WIDTH` for the register. The `select!` macro chooses the next state from the current value `s`. Only the red state checks `go`. The fallback arm `_ => s` holds any unused encoding.

## Verilog

```verilog
{{#include ../../../koel/tests/snapshots/examples__fsm_verilog.snap:5:}}
```
