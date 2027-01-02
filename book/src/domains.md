# Clock domains

Every `Signal` carries a clock domain in its type: `Signal<W, D>`. `D` defaults to `Sys`, so `Signal<8>` is `Signal<8, Sys>` and single-clock designs never mention domains. The domain exists only in Rust types. The Verilog does not change.

## Declaring domains

One unit struct per clock, with `#[derive(Domain)]`:

```rust
#[derive(Domain)]
struct Eth;

#[koel::module]
fn top(sys_clk: Clock, eth_clk: Clock<Eth>, en: Signal<1>, rx_valid: Signal<1, Eth>) -> Signal<1> {
    let sys = RegSpec::new(sys_clk);  // RegSpec<Sys>
    let eth = RegSpec::new(eth_clk);  // RegSpec<Eth>
    // ...
}
```

`RegSpec<D>` takes a `Clock<D>` and an optional one-bit reset in the same domain. `Reset<D>` is an alias for `Signal<1, D>`. `reg`, `reg_fb` and `.enable` need the data in the spec's domain.

## Mixing domains is a type error

```rust
let bad = rx_valid & en;
// error[E0277]: expected `koel::Signal<1, Eth>` or a compatible integer, found `koel::Signal<1>`
```

The same holds for `mux`, comparisons, `concat`, and bundles passed to `reg_fb`.

Write combinational helpers generic over the domain so they work anywhere:

```rust
fn parity<D: Domain, const W: usize>(x: Signal<W, D>) -> Signal<1, D> { /* ... */ }
```

## Crossing

`sync2(&spec, s)` moves a 1-bit signal into `spec`'s domain through two flops marked `(* ASYNC_REG = "TRUE" *)`:

```rust
let valid_sys = sync2(&sys, rx_valid); // Signal<1, Sys>
```

Input pins with no clock (buttons, UART RX) use the `Async` marker. `Async` is not a `Domain`, so a `Signal<1, Async>` cannot feed any logic except `!` until `sync2` moves it into one. For a reset pin, use [`sync_release`](registers.md#asynchronous-reset).

`unsafe { assume_domain(s) }` relabels a signal without a synchroniser. Use it for signals that are static while the other domain reads them, such as configuration registers. It is `unsafe` so every unchecked crossing shows up in `grep unsafe`.

## Clocks from a PLL

`extern_module!` takes output clocks in the same `clocks` list as input clocks. yosys reads each port's direction from the Verilog:

```rust
koel::extern_module! {
    mod pll {
        files: ["ip/pll.v"],
        module: "pll",
        clocks: [clk_in, clk_fast],
    }
}

let pll = pll::instance(clk, pll::Inputs { rst });
let clk_fast: Clock<Fast> = pll.clk_fast;
let fast = RegSpec::new(clk_fast); // RegSpec<Fast>
```

Each output clock has its own domain, and the other outputs stay in the domain of the inputs. Write the clock's type as above. Without it, Rust infers the domain from the first signal you use with the clock, as it does for `input("clk")`, so a register that reads a `Sys` signal puts the clock in `Sys`.

A clock buffer's output is the same clock as its input, so give it the same domain: `let clk: Clock = buffer.clk_out;`.

If you don't use one of the listed output clocks, Rust has nothing to infer its domain from and asks for a type. Leave that clock out of `clocks`, or name every domain at once: `let pll: pll::Outputs<Sys, Fast> = pll::instance(clk, pll::Inputs { rst });`.

In simulation, `step` and `tick` drive only input clocks. The module's Verilog has to produce the edges of its output clocks.

## Bundles and streams

`#[derive(Bundle)]` on a struct of signals lets `reg`, `reg_fb` and `mux` treat it as one value. A bundle with fields in domain `Eth` cannot be registered on a `Sys` clock.

```rust
#[derive(Bundle)]
struct RxState<D> {
    busy: Signal<1, D>,
    shift: Signal<8, D>,
}

let s = reg_fb(&spec, |s: RxState<D>| RxState { busy: /* ... */, shift: /* ... */ });
```

`Stream<W, D>` is a bundle of `valid` and `data`. It is not `Copy`: passing it to a consumer moves it, so feeding one stream to two consumers is a compile error. `examples/uart.rs` builds a UART receiver and transmitter on it.

## What the types do not check

- `sync2` guarantees a synchroniser exists, not that two flops give enough MTBF at your clock rate.
- Bits synchronised separately and then combined can glitch (reconvergence). The types allow it.
- Choose a crossing scheme that fits the data. A Gray-coded counter can transfer a pointer. For a stream of words, use an asynchronous FIFO or a handshake that holds the data stable until the receiver acknowledges it.
