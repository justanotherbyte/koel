# Formal verification

A four-entry FIFO needs three bits to represent its occupancy. That leaves three spare encodings. Can a legal sequence of pushes and pops ever put the counter in state 5, 6 or 7?

A simulation can fill the queue, drain it and check the result. To answer the question for *every* legal sequence, we need to say what “legal” means and what the FIFO promises in return.

## Write the contract next to the logic

In the [FIFO](examples/fifo.md), `n` is the occupancy and `w` and `r` are two-bit write and read pointers. The module imports `koel::formal::props` and uses the same `RegSpec` as its pointer and occupancy registers.

```rust
{{#include ../../koel/examples/fifo.rs:36:41}}
```

- **Assume** restricts the inputs the checker may choose. Here the caller must never push into a full FIFO or pop from an empty one. Even a simultaneous pop doesn’t permit a push when full.
- **Assert** states what must hold on every allowed cycle. The count stays in range, and the distance between the pointers agrees with the low two bits of the count. The subtraction wraps modulo four, so equal pointers are legal at both zero and four.
- **Cover** asks for one allowed execution that reaches a particular state. Four consecutive pushes from empty should reach `full`.

The cover point helps catch a misleading proof. If you accidentally assume `!push`, the count stays at zero and both assertions pass. The FIFO can never fill. A successful cover rules out that particular mistake. It still tells you nothing about the order of the data coming out.

## Run the proof and cover separately

Koel translates the circuit into a BTOR2 model for rIC3. Put the [`rIC3` executable](https://github.com/gipsyh/rIC3) on your path and run these tests from the repository root.

```sh
cargo test -p koel --test formal fifo_proves -- --exact
cargo test -p koel --test formal fifo_fills_up -- --exact
```

Here are the tests from `koel/tests/formal.rs`. The test file imports the example as `fifo_ex` and the checker as `koel::formal::Ric3`.

```rust
{{#include ../../koel/tests/formal.rs:259:263}}
```

The empty bodies are intentional. The attribute elaborates the eight-bit FIFO and finds the properties already in it. Choose the mode according to the question you want to answer.

| Mode | What a passing test establishes |
| --- | --- |
| `prove` | Every assertion holds for arbitrarily long executions under the assumptions. |
| `bmc = 10` | No assertion failed within the ten-cycle bound. A later failure is still possible. |
| `cover = 6` | Each cover point was reachable within six cycles. Different points can have different witnesses. |

A missed cover might need a longer run. An inconclusive checker result also fails the test. Read the failure message before treating either as a design bug.

## Pick a checker

Proofs run on one of two rIC3 engines. Bounded checks and covers always use `Ric3`.

| Checker | Use it when | If it can't prove the asserts |
| --- | --- | --- |
| `Ric3`, the default | You want a proof without writing helper asserts. Start here. | It can run for minutes or never finish on a deep datapath. |
| `KInduction` | `Ric3` doesn't finish, and you can describe how the registers relate. | It stops after 20 cycles and says the asserts are not inductive. |

```rust
use koel::formal::{Formal, KInduction, props};

#[koel::formal(fifo_ex::fifo::<8>, prove, checker = KInduction)]
fn fifo_proves_by_induction() {}

#[koel::formal(prove)]
fn digit_skips_twelve(f: &mut Formal<KInduction>) {
    let en: Signal<1> = f.any();
    let n = reg_fb(&f.spec(), |q: Signal<4>| {
        mux(en, mux(q.eq(9), constant(0), q + 1), q)
    });
    let p = props(&f.spec());
    p.assert("inv_digit", n.le(9));
    p.assert("not_twelve", n.ne(12));
}
```

`KInduction` starts from **any** state where the asserts have held for a few cycles, including states the design never reaches. Remove `inv_digit` and it can start at 11, wait there, then step to 12. The test then fails with this message, although `not_twelve` is true.

```text
the asserts are not inductive within 20 cycles, but none fails in the first 20 cycles
```

Add an assert that rules out the unreachable states, as `inv_digit` does. Koel proves it along with the others, so a wrong one can't hide a bug. If it fails within 20 cycles you get a counterexample. If you suspect a failure after that, look for it with `Ric3` and a larger `bmc = N`.

## Know the starting state

One model step represents one rising edge. Registers with resets start at their reset values. An async reset also changes a register's output on the cycle it is high. Other registers can start at any value. Reset remains a free input, so it can recur during the proof. Koel skips a property on cycles when its own reset is asserted.

For a rule about two consecutive cycles, guard the first sample. For example, this extra assertion belongs just after the FIFO’s other properties.

```rust
use koel::formal::{implies, past, past_valid, stable};

let both = past(&spec, push & pop);
p.assert("exchange_preserves_count",
    implies(past_valid(&spec) & both, stable(&spec, n)));
```

The current count reflects the **previous** requests. `past_valid` is low initially and immediately after reset, when there’s no useful previous sample to compare against. It needs a reset in the spec. Without the guard, `past` can supply an arbitrary initial value.

## Check the caller too

When the FIFO is the top-level design, its assumptions constrain the model. When another module or a test harness calls the FIFO, Koel turns those assumptions into **assertions**. This catches callers that violate the FIFO’s contract.

Here’s a harness that leaves the read side unconstrained. It needs `Formal`, `Ric3` and `props` from `koel::formal`.

```rust
#[koel::formal(bmc = 10)]
fn check_reader(f: &mut Formal<Ric3>) {
    let q = fifo_ex::fifo::<8>(f.clock(), f.reset(), f.any(), f.any(), f.any());
    props(&f.spec()).assume("room", !q.full);
}
```

Each `f.any()` creates an independent input that can change every cycle. The checker can set `pop = 1` immediately, while the FIFO is empty. The assumption about space does nothing to prevent that read.

For a module that takes a `#[derive(Interface)]` struct, `f.any_struct()` makes an input for every field. List only the fields you want to control. Here `DriverIn` has other fields, such as `pin`, and a new one needs no change to the harness.

```rust
let i = DriverIn {
    start: start & !busy,
    ..f.any_struct()
};
```

A counterexample names these inputs after their fields, such as `any_3_pin`. If the struct has a `Clock` field, set it to `f.clock()`. A struct with an `Inout` field can't be checked.

Run the repository’s regression test to see the failure. It uses `#[should_panic]`, so Cargo reports success when the expected counterexample appears.

```sh
cargo test -p koel --test formal fifo_contract_checked_in_a_harness -- --nocapture
```

Look for `no_pop_when_empty` and the trace length. Koel tries to replay the failure with Icarus Verilog and reports the path to `counterexample.vcd` under `sim_build/`. Inspect `empty` and `pop` together at the failing edge. If the checker chose initial register values that simulation cannot reproduce, Koel reports that discrepancy.

For a standalone harness, constrain both requests at its boundary. The passing version names them so the assumptions can refer to the inputs actually connected to the FIFO.

```rust
{{#include ../../koel/tests/formal.rs:267:276}}
```

In a real integration, connect the actual reader and writer instead. Leave the FIFO’s checks in place so a bad request from either controller can still fail the proof.

## Look inside the design

An inductive proof often has to relate the harness's model to a register that the module doesn't return. `peek` finds that register by the name its `let` gave it, so the module needs no extra port.

```rust
{{#include ../../koel/tests/formal.rs:peek}}
```

Call the module before you peek. Koel panics if no signal has the name yet, if its width is wrong, or if the name fits more than one signal. Names given by [`.named("x")`](modules.md#names-inside-the-module) count too. Use it when two signals share a name, or for a `let` that Koel doesn't name, such as the tuple pattern `let (a, b) = ..`.

Two instances of a module repeat every name inside it, so peeking at its registers panics. Prove such a module in a harness with one instance. The harness's own `let` bindings get no names, so they can't clash with the design.

## Scope of the result

These assertions check bookkeeping. A FIFO that returned zero on every read could still pass. The [cookbook simulation](examples/fifo.md) checks a sequence of distinct words. A proof of ordering would need a property relating accepted writes to later reads.

The current BTOR2 backend supports a single clock and rejects external Verilog instances and [inout ports](modules.md#inout-ports). For a design with [imported RTL](examples/sram.md), prove the Koel logic separately and simulate the assembled design.
