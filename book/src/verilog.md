# Verilog output

`circuit.to_verilog()` returns one Verilog-2001 module as a `String`.

```rust
std::fs::write("counter.v", counter::circuit().to_verilog())?;
```

For the counter from the [introduction](introduction.md) it prints:

```verilog
{{#include ../../koel/tests/snapshots/examples__counter_verilog.snap:5:}}
```

## Layout of the module

1. The port list. Ports keep the names from the function signature.
2. A `reg` or `wire` declaration per live node.
3. One `assign` per combinational node, in dependency order.
4. One `always @(posedge clk)` block per clock and reset pair.

## Names

- Ports keep their names.
- Named nodes keep their names. A name that is already taken gets `_1`, `_2`, ... appended. That is why the adder's internal `sum` prints as `sum_1`: the output port owns `sum`.
- Unnamed nodes print as `_t0`, `_t1`, ...

## What is left out

koel drops logic that no output depends on. Input ports stay even when unused, so the module interface matches the function signature.

Identical nodes are merged when they are built: `a + b` written twice produces one adder.
