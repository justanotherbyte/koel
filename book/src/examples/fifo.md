# Four-entry FIFO

Use this queue when a producer can hand off a word before the consumer is ready. The consumer sees the oldest word on `data` whenever `empty` is low. It takes that word by asserting `pop` for a rising edge.

Run the eight-bit version from the repository root with Icarus Verilog installed.

```sh
cargo run --example fifo
```

## Keep track of the extra state

Four addresses fit in two bits, but the occupancy ranges from zero through four. The extra bit distinguishes an empty queue from a full one after the write pointer wraps back to the read pointer.

```rust
{{#include ../../../koel/examples/fifo.rs:3:33}}
{{#include ../../../koel/examples/fifo.rs:43:49}}
```

`Mem::<W, 2>` stores words of width `W` at two-bit addresses. The read is combinational. A write uses the current address at the clock edge, then the pointer advances. Both pointers wrap naturally because addition preserves their width.

## Decide who handles backpressure

The caller must withhold `push` while full and `pop` while empty. The example’s [formal assumptions](../formal.md) describe this rule. They add no gates to block illegal requests. If your upstream logic presents requests unconditionally, qualify them before driving the FIFO.

Here’s what happens starting from reset. The consumer samples the head **before** the edge.

| Request | Word taken | Queue after the edge, oldest first |
| --- | --- | --- |
| Push A | — | A |
| Push B | — | A, B |
| Push C and pop | A | B, C |
| Pop | B | C |
| Pop | C | Empty |

The middle exchange advances both pointers and leaves the count unchanged. The same exchange is illegal at either boundary under this contract.

## Sample before advancing

The [complete example](https://github.com/justanotherbyte/koel/blob/main/koel/examples/fifo.rs) writes three distinct bytes and drains the queue.

```rust
{{#include ../../../koel/examples/fifo.rs:62:69}}
```

Moving the assertion after `step()` would check the next word. After the last pop, only `empty` matters. Resetting the pointers and count makes the queue empty without clearing the memory.
