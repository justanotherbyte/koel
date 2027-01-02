# Compile-time and elaboration checks

Suppose you want one byte of a 16-bit word. Both of these functions contain a width mistake. Only one will get past `cargo check`.

```rust
#[koel::module]
fn first(word: Signal<16>) -> Signal<8> {
    word.bits(8, 0)
}

#[koel::module]
fn second<const LO: usize>(word: Signal<16>) -> Signal<8> {
    word.bits(LO + 8, LO)
}
```

The inclusive range 8 down to 0 selects **nine** bits. In `first`, both bounds are integer literals, so `#[koel::module]` gives the slice the type `Signal<9>`. Rust rejects it where the signature promises eight bits:

```text
error[E0308]: mismatched types
  |
2 | fn first(word: Signal<16>) -> Signal<8> {
  |                               --------- expected `koel::Signal<8>` because of return type
3 |     word.bits(8, 0)
  |          ^^^^ expected `8`, found `9`
```

In `second`, the bounds are ordinary Rust values. Rust infers an eight-bit result for `bits` from the return type. Koel sees the bounds when you run `second::circuit::<0>()` and reports the mismatch then.

The fixes are `word.bits(7, 0)` and `word.bits(LO + 7, LO)`. The difference matters when you test a generator. Compiling the generator checks its Rust types. Elaborating it checks the particular hardware you asked it to build.

## What the types tell you

A `Signal<W, D>` carries two pieces of information across every function boundary. Arithmetic requires matching widths and domains. If a byte counter increments by a four-bit amount, make the conversion explicit.

```rust
#[koel::module]
fn advance(count: Signal<8>, delta: Signal<4>) -> Signal<8> {
    count + delta.zext::<8>()
}
```

This addition wraps at 256. If you need the carry, widen **both** operands to nine bits before adding. Widening the result afterwards can only extend the eight bits you kept.

The second type parameter defaults to `Sys`. Changing `delta` to `Signal<4, Eth>` makes the addition fail even after widening. Extending a signal preserves its clock domain. Choose a transfer protocol that delivers a coherent word in the receiving domain. Synchronizing each bit separately can give you a mixture of two words. See [Clock domains](domains.md).

### One driver, many readers

A `Wire` gives you a handle to a connection you intend to make later. Reading it borrows the handle. Driving it consumes the handle.

```rust
let w = Wire::<8>::new();
let next = w.q() + 1;
let zero = w.q().eq(0);
w.assign(a);
w.assign(b); // Rust reports use of a moved value
```

If a control signal chooses the driver, replace both assignments with `w.assign(mux(sel, a, b))`. Both sources exist in the circuit. The mux chooses which value reaches the wire.

Ownership prevents a second assignment, but Rust can still drop the handle before the first. Koel checks for undriven wires and registers during elaboration. If you see “declared but never assigned”, look for an early return or a Rust configuration branch that skips `assign`.

## What the graph tells you

Each call to `circuit()` starts a fresh graph. A signal is a handle into that graph, so keep reusable logic in functions that create signals on demand. Caching a signal between builds will give you a “signal from a different circuit” error.

A graph also tells Koel whether a feedback path crosses a clock edge. This accumulator has one driver and matching widths, yet it cannot elaborate.

```rust
#[koel::module]
fn accumulate(a: Signal<4>) -> Signal<4> {
    let w = Wire::<4>::new();
    let current = w.q().named("current");
    let next = (current + a).named("next");
    w.assign(next);
    current
}
```

Follow the names in the loop diagnostic. To compute `next`, the adder needs `current`. The only source for `current` is that same adder. If the intent is to add once per cycle, put the previous sum in a register.

```rust
#[koel::module]
fn accumulate(clk: Clock, rst: Reset, a: Signal<4>) -> Signal<4> {
    let spec = RegSpec::new(clk).reset(rst);
    reg_fb(&spec, |current: Signal<4>| current + a)
}
```

This changes the timing. If the interface promises a combinational result, look for the missing independent input instead.

## Test the configurations you ship

A plain Rust test can exercise elaboration without a simulator. For the [FIFO](examples/fifo.md), you could put this next to the module.

```rust
#[test]
fn supported_word_widths() {
    let _ = fifo::circuit::<1>();
    let _ = fifo::circuit::<8>();
    let _ = fifo::circuit::<32>();
}
```

Include the smallest supported width and configurations that take different Rust branches. A slice that works on a 32-bit bus may reach past the end of a narrower one.

A successful build still leaves a question open. Does the circuit do what the caller expects? Swapping the inputs to a mux can pass every check here. Use [simulation](simulation.md) for concrete transactions and [formal verification](formal.md) for rules that should hold across all legal inputs.
