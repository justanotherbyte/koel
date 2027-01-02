# Signals

`Signal<W>` is a handle to a `W`-bit value in the circuit being built. It is `Copy`, so pass it around freely. Creating a signal adds a node to the graph; it computes nothing.

`W` is a const generic of at least 1, with no upper limit.

## Inputs

Inside `Circuit::build`, one typed signal can determine the width and clock domain of another input.

```rust
let a: Signal<8> = input("a");
let sum = a + input("b");
let selected = mux(input("sel"), input("c"), a);
```

Here `b` and `c` are 8-bit signals and `sel` is a 1-bit signal. To specify the type directly, use `Signal::<8>::input("a")` with `koel::prelude::*` in scope.

## Constants

Use literals directly in expressions. For a standalone constant, give the result a signal type.

```rust
let one: Signal<8> = constant(1);
let next = one + 1;
```

Use `TryFrom` or `TryInto` when the value could be out of range. Both conversions return a `Result` and accept all primitive integer types.

```rust
Circuit::build("increment", || {
    let a: Signal<8> = input("a");
    let limit = Signal::<8>::try_from(200u16).unwrap();
    let zero: Signal<8> = 0.try_into().unwrap();
    output("y", mux(a.lt(limit), a + 1, zero));
});
```

Constants wider than 128 bits come from `Bits`, an unsigned value of any width:

```rust
let key: Signal<512> = constant(Bits::from_hex("dead_beef_0123_4567_89ab_cdef_0000_0000_0000_0000_0001"));
let q = reg(&spec, d).reset_to(Bits::ones(512));
```

`Bits::from_hex` takes the smallest width that holds the value. `_` separators are allowed. A value narrower than the signal is zero-extended. A wider one is an error.

For an 8-bit signal, values from 0 through 255 succeed. Negative values and larger values return `ConstantError::OutOfRange`. Invalid widths and conversions outside elaboration also return errors. A failed conversion adds no node. Invalid literals used directly in operators, `mux`, or `constant` cause elaboration to panic.

## Operators

Arithmetic and bitwise operators preserve the signal width. The right operand can be a matching signal or an integer, as in `count + 1` or `flags & 0xf`.

| Rust | Verilog | Notes |
|---|---|---|
| `a + b` | `a + b` | wraps at `W` bits |
| `a - b` | `a - b` | wraps at `W` bits |
| `a & b` | `a & b` | |
| `a \| b` | `a \| b` | |
| `a ^ b` | `a ^ b` | |
| `!a` | `~a` | one operand |

Logical shifts take a `usize` count fixed during elaboration. Both `q << 1` and `q >> 1` keep the width and clock domain of `q`, discard bits shifted out, and fill vacated bits with zeros. A count of zero leaves the value unchanged. A count of `W` or more yields zero.

## Comparisons

Inside `#[koel::module]` and `#[koel::formal]` harnesses, compare signals with `==`, `!=`, `<`, `<=`, `>` and `>=`. Either side can be an integer. Ordering is unsigned. The result is a one-bit signal in the same clock domain.

```rust
#[koel::module]
fn window<const N: usize>(x: Signal<8>) -> Signal<8> {
    let limit = if N < 8 { 100 } else { 200 };
    let hit = (3 <= x) & (x < limit);
    mux(hit, x, 0)
}
```

Rust evaluates `N < 8` as a boolean during elaboration. The two comparisons involving `x` build hardware. Use `mux` to select a value with a signal. Parenthesize comparisons before combining them because `&` and `|` bind more tightly than comparisons in Rust.

In ordinary functions, nested items and arguments to other macros, use the corresponding methods `.eq()`, `.ne()`, `.lt()`, `.le()`, `.gt()` and `.ge()`. If Rust cannot infer a closure parameter's signal type, annotate it, as in `|x: Signal<8>| x < 10`.

## Changing width

```rust
let a: Signal<4> = input("a");
let z: Signal<8> = a.zext();        // zero-extend
let s: Signal<8> = a.sext();        // sign-extend
let lo = a.bits(1, 0);              // bits 1 and 0, a Signal<2>
let top: Signal<1> = a.bit(3);
let both: Signal<12> = s.concat(a); // {s, a}: s is the high bits
```

Inside `#[koel::module]`, a slice with two integer literals has a known width. `x.bits(4, 0)` is a `Signal<5>`, so you can use it anywhere in an expression:

```rust
let same = x.bits(14, 5) == y.bits(14, 5);
```

Using that slice as another width is a compile error. So is `x.bits(0, 4)`, with the bounds reversed.

With other bounds, such as `x.bits(LO + 3, LO)`, Rust infers the width from where the slice is used. Where it can't, write `x.bits::<4>(LO + 3, LO)`. Do the same in ordinary functions, nested items and arguments to other macros, even with literal bounds. An explicit width is also how a literal slice becomes a generic `Signal<W>`, as in `if W == 8 { x.bits::<W>(7, 0) }`.

To join more than two signals, use `cat!`. It takes any number of signals in one clock domain, highest bits first. A `bits(hi, lo)` inside it needs no width of its own:

```rust
let next: Signal<8> = cat! { rx, buffer.bits(7, 1) };
let frame: Signal<10> = cat! { stop, data, constant::<1, _>(0) };
```

An integer has no width, so wrap it in `constant` as above.

For the other methods, Rust infers the target width from the annotation or from where the value is used. When an inferred or written width for `bits(hi, lo)` does not equal `hi - lo + 1`, elaboration panics:

```text
koel: width mismatch in #1 (Select { hi: 3, lo: 0 }): input widths [4], output width 3
```

`bit` also takes a signal of any width as its index, in the same clock domain:

```rust
let x: Signal<8> = input("x");
let idx: Signal<3> = input("idx");
let b = x.bit(idx);                 // x[idx]
```

A signal index past the top bit gives 0, as if you had shifted right by the index and read bit zero. Koel emits a range check only when the index is wide enough to go past the top. A 4-bit `idx` gives `idx < 4'd8 ? x[idx[2:0]] : 1'd0`. A constant index past the top panics during elaboration.

## Mux

`mux(sel, a, b)` is `sel ? a : b`:

```rust
let max = mux(a.lt(b), b, a);
```

Either branch can be an integer. When both are integers, give the result a signal type so Rust knows the width.

```rust
let next = mux(clear, 0, count + 1);
let capped = mux(count.lt(10), count, 10);
let code: Signal<8> = mux(valid, 1, 0);
```

## When

For several conditions in priority order, `when!` takes the first true one, like an `if / else if / else` chain:

```rust
let next = when! {
    clear => 0,
    load => data,
    count.lt(10) => count + 1,
    _ => count,
};
```

It builds the same hardware as `mux(clear, 0, mux(load, data, mux(count.lt(10), count + 1, count)))`. Values can be anything a `mux` branch takes. The `_` arm is required and comes last. Koel doesn't rewrite `==` and `<` inside a macro, so write conditions with `.eq` and `.lt`.

## Select

To choose by value instead of by condition, `select!` maps each value of an index signal to an output:

```rust
let y: Signal<8> = select!(op {
    0b00 => a + b,
    0b01 => a - b,
    0b10 => a & b,
    _ => 0,
});
```

Keys are integer constants. The `_` arm covers every key not listed. Without it, elaboration panics unless the arms cover every value of `op`. A key listed twice, or a key that doesn't fit in `op`, fails `cargo build`. `cargo check` doesn't evaluate these assertions, so it misses both.

`select!` builds a tree of 2:1 muxes, at most one level per bit of `op`. Arms can be bundles. The [traffic light](examples/fsm.md) example uses `select!` for its next-state logic.

## Enums

`#[derive(Enum)]` lets the variants of a Rust enum stand in for integer constants:

```rust
#[derive(Enum)]
enum State { Idle, Busy, Done }

let state = Reg::<{ State::WIDTH }>::new(&spec).reset_to(State::Idle);
let s = state.q();
state.assign(select!(s {
    State::Idle => mux(go, State::Busy, s),
    State::Busy => State::Done,
    _ => State::Idle,
}));
let done = s == State::Done;
```

Each variant has its Rust discriminant as its value, so `enum Opcode { Load = 0x03, Op = 0x33 }` sets the encoding. `WIDTH` is the number of bits that holds every variant. The derive also implements `Clone` and `Copy`, so deriving them again is a compile error. Variants can't have payloads.

`State::next(s)` is the variant declared after the one in `s`. The last variant wraps around to the first, and so does any value that isn't a variant:

```rust
state.assign_fb(|s| mux(go, State::next(s), s));
```

It follows the order of declaration, not the discriminants.

Both branches of a `mux` can be variants. Inside a `when!` or `select!` arm or another `mux`, Rust takes the width from the other arms. Otherwise, give the result a signal type:

```rust
let next: Signal<{ State::WIDTH }> = mux(go, State::Busy, State::Idle);
```

In a test, variants work with `Dut` too. `assert_eq!` also needs `#[derive(Debug)]` on the enum:

```rust
dut.set("op", Opcode::Load);
dut.step();
assert_eq!(dut.get("last"), Opcode::Load);
```

Put the signal on the left of a comparison: `s == State::Done`. `s` is still a plain `Signal<2>`, so Koel doesn't stop you from comparing it with a variant of another enum. Using a variant as a signal narrower than `WIDTH` fails `cargo build`, but not `cargo check`.
