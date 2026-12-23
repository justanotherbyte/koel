# <img class="koel-logo" src="logo.svg" alt="Koel" width="180"> {#koel}

Koel is a Rust library for writing register-transfer level (RTL) hardware. You describe a circuit with Rust functions, then use the same design to generate Verilog or SystemVerilog, run a simulation, or prove a property.

The useful distinction is **when the Rust runs**. A Rust loop can build eight copies of an adder. A register can reuse one adder over eight clock cycles. You choose the architecture by writing down the logic and the registers that separate cycles.

That makes Koel a good fit when you want to share logic across several designs. A packet parser can take its bus width as a const generic, for example. Rust checks the widths and clock domains in the port types. Koel checks the resulting circuit during elaboration. You can then test each configuration against the same software model in Cargo.

## Count enabled clock edges

Here’s a complete `src/main.rs` for a project with [Koel installed](getting-started.md). The counter wraps at 256. When the enable is low, it must hold its value.

```rust
use koel::hdl::{HDLTransformer, Output, Verilog};
use koel::prelude::*;
use koel::formal::{implies, past, past_valid, props, stable};

#[koel::module]
fn counter(clk: Clock, rst: Reset, en: Signal<1>) -> Signal<8> {
    let spec = RegSpec::new(clk).reset(rst);
    let count = reg_fb(&spec, |q: Signal<8>| q + 1).enable(en);

    let held = past_valid(&spec) & !past(&spec, en);
    props(&spec).assert("holds_when_disabled", implies(held, stable(&spec, count)));
    count
}

fn main() -> std::io::Result<()> {
    Verilog.write(&[counter::circuit()], Output::File("counter.v".as_ref()))
}

#[koel::test(counter)]
fn counts(dut: &mut Dut<Icarus>) {
    dut.set("rst", 1);
    dut.step();
    dut.set("rst", 0);
    dut.set("en", 1);
    dut.step();
    assert_eq!(dut.get("out"), 1);
}

#[koel::formal(counter, prove)]
fn holds_when_disabled() {}
```

Calling `counter::circuit()` runs the function once to build a graph. Koel calls this **elaboration**. The closure receives a handle to the register’s current output, `q`. The expression `q + 1` wires an eight-bit adder back to its input. On each rising edge, reset takes priority over enable.

The two tests ask different questions. The simulation checks one particular sequence of clock edges. The proof asks whether *any* sequence can change the count while disabled. It looks at the **previous** enable because that’s the input that determined the value we see now. The history guard skips the first sample and the sample after reset.

| Run | What to expect |
| --- | --- |
| `cargo run` | Writes `counter.v` with inputs `clk`, `rst`, `en` and output `out`. |
| `cargo test counts` | Icarus Verilog simulates reset and one enabled edge. |
| `cargo test holds_when_disabled` | The rIC3 model checker proves the hold property. |

If you inspect `counter.v`, you’ll see three registers besides the counter. They track whether history is valid, the previous enable and the previous count. Koel emits that logic but leaves out the assertion itself.

Only the tests need external tools. Put `iverilog` and `vvp` on your path for simulation and `rIC3` for the proof.

## Where to go next

- [Getting started](getting-started.md) walks through a first project and its generated RTL.
- [Compile-time and elaboration checks](errors.md) explains which mistakes you can catch before simulation.
- [Formal verification](formal.md) follows a FIFO contract from the first assumption to a counterexample.
- The cookbook includes a [FIFO](examples/fifo.md), [SPI transmitter](examples/spi.md), [UART](examples/uart.md) and [existing Verilog RAM](examples/sram.md).

Koel is in alpha. Expect API changes between releases.
