# Elaboration errors

> [!WARNING]
> These docs haven't been written yet. Expect them to be incomplete and likely incorrect.

koel checks a circuit while `circuit()` or `Circuit::build` runs. A failed check panics with a message that starts with `koel:`. Named signals appear in backticks; unnamed ones appear as `#<node> (<op>)`.

## Width mismatch

```rust
let a: Signal<4> = input("a");
let x: Signal<3> = a.bits(3, 0); // 4 bits selected, 3 requested
```

```text
koel: width mismatch in #1 (Select { hi: 3, lo: 0 }): input widths [4], output width 3
```

Shrinking with `zext` or `sext` fails the same way. A width of 0 fails with `has width 0`.

## Combinational loop

```rust
let w = Wire::<4>::new();
w.q().named("w");
let x = (w.q() + a).named("x");
w.assign(x);
```

```text
koel: combinational loop: `w` -> `x` -> `w`
```

Put a register in the loop, or rethink the logic.

## Register never assigned

```rust
let r = Reg::<4>::new(&spec);
output("o", r.q());
drop(r); // no r.assign(...)
```

```text
koel: register #1 (Reg { clock: NodeId(0), reset: None, reset_value: 0, enable: None }) declared but never assigned
```

The compiler warns about this first: `Reg` and `Wire` are `#[must_use]`.

## Duplicate port

```rust
let a: Signal<1> = input("a");
output("a", a);
```

```text
koel: duplicate port name `a`
```

## Signal outside elaboration

```rust
let one: Signal<4> = constant(1); // not inside a module
```

```text
koel: signal used outside module elaboration; build circuits with `Circuit::build` or a `#[koel::module]` function's `circuit()`
```

A signal carried from one circuit into another fails with `koel: signal from a different circuit used while elaborating ...`.
