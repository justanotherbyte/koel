# Counter

> [!WARNING]
> These docs haven't been written yet. Expect them to be incomplete and likely incorrect.

An 8-bit counter with enable and synchronous reset. The test resets it, counts 300 cycles through the wrap at 256, then checks it holds when enable drops.

```sh
cargo run --example counter
```

## Source

```rust
{{#include ../../../koel/examples/counter.rs}}
```

`reg_fb` hands the register's output `q` to the closure, and the closure returns `q + 1`. `.enable(en)` holds the count while `en` is low.

## Verilog

```verilog
{{#include ../../../koel/tests/snapshots/examples__counter_verilog.snap:5:}}
```
