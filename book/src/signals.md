# Signals

`Signal<W>` is a handle to a `W`-bit value in the circuit being built. It is `Copy`, so pass it around freely. Creating a signal adds a node to the graph; it computes nothing.

`W` is a const generic between 1 and 64.

## Constants

```rust
let one: Signal<8> = constant(1);
```

## Operators

These take two signals of the same width and return that width:

| Rust | Verilog | Notes |
|---|---|---|
| `a + b` | `a + b` | wraps at `W` bits |
| `a - b` | `a - b` | wraps at `W` bits |
| `a & b` | `a & b` | |
| `a \| b` | `a \| b` | |
| `a ^ b` | `a ^ b` | |
| `!a` | `~a` | one operand |

Comparisons return `Signal<1>`:

| Rust | Verilog |
|---|---|
| `a.eq(b)` | `a == b` |
| `a.lt(b)` | `a < b`, unsigned |

Rust's `==` and `<` compare Rust values, so koel uses methods instead.

## Changing width

```rust
let a: Signal<4> = input("a");
let z: Signal<8> = a.zext();        // zero-extend
let s: Signal<8> = a.sext();        // sign-extend
let lo: Signal<2> = a.bits(1, 0);   // bits 1..=0
let top: Signal<1> = a.bit(3);
let both: Signal<12> = s.concat(a); // {s, a}: s is the high bits
```

Rust infers the target width from the annotation or from where the value is used. When `bits(hi, lo)` asks for a width that does not equal `hi - lo + 1`, elaboration panics:

```text
koel: width mismatch in #1 (Select { hi: 3, lo: 0 }): input widths [4], output width 3
```

## Mux

`mux(sel, a, b)` is `sel ? a : b`:

```rust
let max = mux(a.lt(b), b, a);
```

Nest muxes for more than two choices. The [traffic light](examples/fsm.md) example does this for its next-state logic.
