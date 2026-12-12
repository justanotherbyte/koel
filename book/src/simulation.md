# Simulation

`Dut` (device under test) wraps a `Circuit` and runs it cycle by cycle in Rust. Use it in `#[test]` functions.

```rust
dut!(dut = counter);
```

`dut!(dut = counter)` elaborates the module and binds `let mut dut = Dut::new(&circuit)`. `Dut::new` loads every register with its reset value and settles the logic. For a hand-built `Circuit`, call `Dut::new(&c)` directly.

## Methods

| Method | Does |
|---|---|
| `dut.set("en", 1)` | Drives an input port. The value is masked to the port width. |
| `dut.eval()` | Settles combinational logic after `set`. |
| `dut.step()` | One rising clock edge: settle, update every register, settle again. |
| `dut.get("out")` | Reads any live signal by its Verilog name. |

`get` reads ports, named nodes and `_tN` temporaries. A name that does not exist panics with `koel: no signal named ...`.

## Combinational circuits

Call `eval` after setting inputs:

```rust
dut.set("a", 9);
dut.set("b", 8);
dut.eval();
assert_eq!(dut.get("sum"), 1);
```

## Sequential circuits

Call `step` once per clock cycle. Reset is synchronous, so hold it for one step:

```rust
dut.set("rst", 1);
dut.step();
assert_eq!(dut.get("out"), 0);

dut.set("rst", 0);
dut.set("en", 1);
for i in 1..=300u64 {
    dut.step();
    assert_eq!(dut.get("out"), i % 256);
}
```

## Limits

`Dut` treats every register as clocked by one shared clock. Each `step` advances all of them, whatever `Clock` their `RegSpec` names.
