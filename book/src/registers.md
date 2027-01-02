# Registers and clocks

Koel has no implicit clock. Every register names its clock, and optionally its reset, through a `RegSpec`.

## Clock, Reset and RegSpec

`Clock` is a distinct type. `Reset` is an alias for `Signal<1>`, also written as `Signal`. With `.reset(rst)`, a register loads its reset value on a rising clock edge if the reset signal is high.

```rust
#[koel::module]
fn delay(clk: Clock, rst: Reset, d: Signal<8>) -> Signal<8> {
    let spec = RegSpec::new(clk).reset(rst);
    reg(&spec, d)
}
```

For an active-low input, use `.reset(!rst_n)`. You can also combine reset sources with `.reset(!rst_n | soft_reset)`. The register still samples the result only on the rising clock edge.

Build one `RegSpec` and share it between registers in the same clock domain. Leave out `.reset(rst)` for registers without a reset.

## Asynchronous reset

With `.async_reset(rst)`, registers load their reset values as soon as `rst` goes high, even if the clock is stopped. ASICs and many existing codebases use this style. Pass a raw reset pin through `sync_release` first:

```rust
#[koel::module]
fn delay(clk: Clock, rst_n: Signal<1, Async>, d: Signal<8>) -> Signal<8> {
    let rst = sync_release(clk, !rst_n);
    let spec = RegSpec::new(clk).async_reset(rst);
    reg(&spec, d)
}
```

`sync_release` is two flops. Its output rises with the pin and falls on the second clock edge after the pin is released, so every register leaves reset on the same edge. Use one `sync_release` per clock. Koel writes no timing constraint for the path from the pin to these two flops, so exclude it in your XDC or SDC file.

A glitch on an async reset resets the registers. Elaboration panics if the reset comes from logic such as `a | b`. Register the result first, or use a pin, a register or an extern module's output. `!` is allowed.

A `RegSpec` takes either `.reset` or `.async_reset`. Calling both panics.

### Registers and memories without the reset

Async-reset registers change when `rst` rises, which can be right at a clock edge. A memory or a register without that reset can then sample a changing value:

```rust
let spec = RegSpec::new(clk).async_reset(rst);
let addr = reg(&spec, next_addr);
log.write(we & !rst, addr, data); // can write the wrong word as `rst` rises
```

Koel does not detect this, and simulation shows a clean result. If the memory must keep its contents through a reset, use a synchronous reset for the logic that drives it:

```rust
let srst = sync2(&RegSpec::new(clk), rst);
let spec = RegSpec::new(clk).reset(srst);
let addr = reg(&spec, next_addr);
log.write(we & !srst, addr, data); // `we` and `data` must come from `spec` logic too
```

`srst` rises up to two clock edges after `rst`, so writes can still finish in that time.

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
