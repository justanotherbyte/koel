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

The state register is declared with `Reg::new` because its next value depends on `s`, its own output, through several comparisons. The states are Rust `const`s, so the test can use the same names.

## Verilog

```verilog
{{#include ../../../koel/tests/snapshots/examples__fsm_verilog.snap:5:}}
```
