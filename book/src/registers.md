# Registers and clocks

Koel has no implicit clock. Every register names its clock, and optionally its reset, through a `RegSpec`.

## Clock, Reset and RegSpec

`Clock` is a distinct type. `Reset` is an alias for `Signal<1>`, also written as `Signal`. On each rising clock edge, a register loads its reset value if the reset signal is high.

```rust
#[koel::module]
fn delay(clk: Clock, rst: Reset, d: Signal<8>) -> Signal<8> {
    let spec = RegSpec::new(clk).reset(rst);
    reg(&spec, d)
}
```

For an active-low input, use `.reset(!rst_n)`. You can also combine reset sources with `.reset(!rst_n | soft_reset)`. The register still samples the result only on the rising clock edge.

Build one `RegSpec` and share it between registers in the same clock domain. Leave out `.reset(rst)` for registers without a reset.

## Three ways to make a register

`reg(&spec, d)` registers a value you already have.

`reg_fb(&spec, |q: Signal<8>| next)` passes the register's own output `q` to a closure that returns the next value. Annotate `q` so Koel knows the width. Use it for counters and accumulators:

```rust
let count = reg_fb(&spec, |q: Signal<8>| q + 1);
```

`Reg::new(&spec)` declares a register now and assigns it later, for when the next value depends on signals you have not built yet:

```rust
let state = Reg::<{ Light::WIDTH }>::new(&spec).reset_to(Light::Red);
let s = state.q();
// ... build `next` from `s` ...
state.assign(next);
```

`.assign_fb` passes the register's output to a closure, like `reg_fb`:

```rust
let count = Reg::<8>::new(&spec);
let done = count.q().eq(9);
count.assign_fb(|q| mux(done, 0, q + 1));
```

A `Reg` dropped without `.assign` or `.assign_fb` fails elaboration.

## Enable and reset value

Chain these on the result of `reg` or `reg_fb`, or on a `Reg`:

```rust
let count = reg_fb(&spec, |q: Signal<8>| q + 1)
    .enable(en)    // hold the value while `en` is low
    .reset_to(7);  // load 7 while reset is high (default 0)
```

Reset wins over enable. Calling `.enable` on a signal that is not a register panics.

## Wires

`Wire::<W>::new()` declares a combinational value to assign later. It is the combinational twin of `Reg::new`. A wire that feeds back into itself without a register in the path is a combinational loop, and elaboration rejects it.

When two modules feed each other, one call needs outputs the other hasn't returned yet. `Wires` declares one wire per signal of a `#[derive(Interface)]` struct:

```rust
#[derive(Interface)]
struct Reply {
    ready: Signal,
    data: Signal<8>,
}

let reply = Wires::<Reply>::new();
let request = client(clk, reply.q());
reply.assign(server(request));
```

Each signal keeps its own clock domain. `assign` takes the handle by value, so a second call is a compile error, and elaboration rejects wires you never assign. Koel checks each signal for a combinational loop separately, so here `ready` may depend on `data`.
