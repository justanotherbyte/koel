# Registers and clocks

koel has no implicit clock. Every register names its clock, and optionally its reset, through a `RegSpec`.

## Clock, Reset and RegSpec

`Clock` and `Reset` are 1-bit input ports with a role. Registers fire on the clock's rising edge. Reset is synchronous and active high.

```rust
#[koel::module]
fn delay(clk: Clock, rst: Reset, d: Signal<8>) -> Signal<8> {
    let spec = RegSpec::new(clk).reset(rst);
    reg(&spec, d)
}
```

Build one `RegSpec` and share it between registers in the same clock domain. Leave out `.reset(rst)` for registers without a reset.

## Three ways to make a register

`reg(&spec, d)` registers a value you already have.

`reg_fb(&spec, |q: Signal<8>| next)` passes the register's own output `q` to a closure that returns the next value. Annotate `q` so koel knows the width. Use it for counters and accumulators:

```rust
let count = reg_fb(&spec, |q: Signal<8>| q + constant(1));
```

`Reg::new(&spec)` declares a register now and assigns it later, for when the next value depends on signals you have not built yet:

```rust
let state = Reg::<2>::new(&spec).reset_to(RED);
let s = state.q();
// ... build `next` from `s` ...
state.assign(next);
```

A `Reg` dropped without `.assign` fails elaboration.

## Enable and reset value

Chain these on the result of `reg` or `reg_fb`, or on a `Reg`:

```rust
let count = reg_fb(&spec, |q: Signal<8>| q + constant(1))
    .enable(en)    // hold the value while `en` is low
    .reset_to(7);  // load 7 while reset is high (default 0)
```

Reset wins over enable. Calling `.enable` on a signal that is not a register panics.

## Wires

`Wire::<W>::new()` declares a combinational value to assign later. It is the combinational twin of `Reg::new`. A wire that feeds back into itself without a register in the path is a combinational loop, and elaboration rejects it.
