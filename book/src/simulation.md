# Simulation

Koel simulates a circuit by handing its Verilog to a real simulator. `Dut<S>` (device under test) runs one circuit on backend `S`:

| Backend | Needs | Build per circuit | Good for |
|---|---|---|---|
| `Icarus` | `iverilog` and `vvp` on `PATH` | about 12 ms | many short tests, X and Z |
| `Verilator` | `verilator` and `g++` on `PATH` | about 0.5 s, plus 2.6 s once | long runs, about 15 M cycles/s |

Koel passes each simulator's behavior through unchanged. An unreset register reads X on Icarus and 0 on Verilator. Pick the simulator whose semantics you want to test against.

Builds are cached in `<temp dir>/koel-sim`, keyed by the generated Verilog and the tool version.

## `#[koel::test]`

```rust
use koel::prelude::*;

#[koel::test(counter)]
fn counts(dut: &mut Dut<Icarus>) {
    dut.set("rst", 1);
    dut.step();
    assert_eq!(dut.get("out"), 0);
}
```

The attribute takes the path of a `#[koel::module]` and becomes a plain `#[test]`. It elaborates `counter::circuit()`, opens it on the backend named by the parameter type, and calls the body. Generic modules take their arguments in the path: `#[koel::test(adder::<4>)]`. Other attributes, such as `#[should_panic]`, stay on the test.

For a hand-built `Circuit`, open it directly:

```rust
let mut dut = Dut::<Verilator>::open(&c)?;
```

## Methods

| Method | Does |
|---|---|
| `dut.set("en", 1)` | Drives an input or inout with a `u64`, `Bits` or a Koel enum variant. Panics if the value needs more bits than the port has. |
| `dut.release("sda")` | Stops driving an inout. |
| `dut.eval()` | Settles combinational logic after `set`. |
| `dut.tick("clk")` | One rising edge on `clk`: drive it low, settle, drive it high, settle. |
| `dut.step()` | `tick` on the circuit's only clock. Requires exactly one clock. |
| `dut.get("out")` | Reads any live signal by its Verilog name, as a `Logic`. |

`get` reads ports, named nodes and `_tN` temporaries. A name that does not exist panics with `koel: no signal named ...`.

`Logic` is `Known(Bits)` or `Unknown(text)`, where `text` is the simulator's own spelling of a value with X or Z bits, such as Icarus's `xx`. A known value has the signal's width. `Logic` compares equal to a `u64` or `Bits` only when known, so `assert_eq!(dut.get("out"), 5)` works on both backends. `.unwrap()` returns the `Bits`, and `.to_u64()` returns a `u64`. Both panic on X or Z, and `to_u64` also panics on a value over 64 bits.

## Inout ports

Every inout starts released. `set` drives it until you call `release`:

```rust
dut.set("dq", 0x12);    // the test drives the bus
dut.eval();
assert_eq!(dut.get("out"), 0x12);

dut.release("dq");      // the circuit drives it
dut.set("we", 1);
dut.eval();
assert_eq!(dut.get("dq"), 0x35);
```

A pin that nobody drives reads Z on Icarus and 0 on Verilator. If the test and the circuit drive different values, Icarus reads X and Verilator reads the OR of the two.

Koel has no pull-up for tests. For an open-drain pin, `set` it to 1 while the circuit releases it, and `release` it before the circuit pulls low.

## Combinational circuits

Call `eval` after setting inputs:

```rust
dut.set("a", 9);
dut.set("b", 8);
dut.eval();
assert_eq!(dut.get("sum"), 1);
```

## Sequential circuits

Call `step` once per clock cycle. Hold a synchronous reset for one step. An [async reset](registers.md#asynchronous-reset) needs only `eval`.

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

With several clocks, call `tick` with each clock's input name, in whatever order and ratio the test needs.

## Waveforms

`open_vcd` opens a `Dut` that dumps every signal, `_tN` temporaries included, to a VCD file:

```rust
let mut dut = Dut::<Icarus>::open_vcd(&counter::circuit(), "wave.vcd")?;
```

For `#[koel::test]`, set `KOEL_VCD=1`. Each test writes `sim_build/<module path>/<test>/dump.vcd` in the crate root:

```sh
KOEL_VCD=1 cargo test counter_on_icarus
# koel/sim_build/sim/counter_on_icarus/dump.vcd
```

Each `eval` advances time by 1ns, so one `step` is a 2ns clock period. The file is complete once the `Dut` is dropped. Icarus puts the signals under `koel_tb.dut`, and Verilator puts them under `TOP.<module>`, or `TOP.koel_top.<module>` if the circuit has an inout.
