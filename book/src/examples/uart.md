# UART loopback

Receive an 8N1 frame on `rxd` and send the decoded byte back on `txd`. A loopback built this way lets you test framing and sampling with a single serial connection. The reply begins only after the receiver has checked the stop bit.

Run the example from the repository root with Icarus Verilog installed.

```sh
cargo run --example uart
```

## Connect the two halves

```rust
use koel::prelude::*;

{{#include ../../../koel/examples/uart.rs:6}}
{{#include ../../../koel/examples/uart.rs:87:92}}
```

`rxd` arrives independently of `clk`, so its type carries the `Async` domain. The receiver calls `sync2` before using the pin. From there the byte stream and transmitter share the system clock.

Set `CLKS_PER_BIT` to the nearest whole number of system cycles per bit. At 100 MHz and 115200 baud that’s 868. The example uses eight to keep the test short. Both halves use the same constant, so a successful echo alone won’t tell you whether you picked the right baud rate for another device.

## Find the middle of each bit

The receiver keeps its timers, flags and shift register together in an `RxState` bundle. Here’s the update inside `uart_rx`.

```rust
{{#include ../../../koel/examples/uart.rs:24:40}}
```

1. Wait for a high level after reset. This keeps the synchronizer’s initial zeros from looking like a start bit.
2. When the synchronized line goes low, load `CLKS / 2` into the countdown. The receiver acts on zero, so the first tick comes `CLKS / 2 + 1` clock edges after the load. With eight clocks per bit that’s five edges. The receiver skips rechecking the start bit at this tick, so a short glitch can start a frame.
3. Sample once per bit for the next eight ticks. UART sends bit 0 first. Inserting each sample at the top shifts the first bit down to position 0 by the eighth sample.
4. At the stop bit, pulse `valid` only if the line is high. A low stop bit discards the byte.

## Send the reply

For `0x53`, the bits on the wire appear in this order.

```text
idle   start   d0 d1 d2 d3 d4 d5 d6 d7   stop
  1      0      1  1  0  0  1  0  1  0     1
```

The transmitter packs the stop bit above the byte and the start bit below it, then sends the low bit first. It accepts a byte only when `valid` and `ready` coincide. The loopback ignores `ready`, so a one-cycle pulse during transmission is lost. Add a [FIFO](fifo.md) if you need to absorb bursts, and pop only when the transmitter accepts the head word.

The [complete source and test](https://github.com/justanotherbyte/koel/blob/main/koel/examples/uart.rs) includes both state bundles. The test drives six frames with an extra idle bit between them, records TX every cycle and decodes the waveform independently. It checks both framing bits and compares the recovered bytes with the original sequence.
