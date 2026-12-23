# SPI transmitter

Send one byte to a peripheral that samples MOSI on rising edges and expects an idle-low clock (SPI mode 0). This controller sends the most significant bit first and releases chip select after each byte. It has no receive path.

From the repository root, run the Icarus simulation.

```sh
cargo run --example spi
```

## Give the first bit time to settle

Drive `data` and pulse `start` for one system clock while `cs_n` is high. On that edge the transmitter captures the byte, asserts chip select and presents bit 7. The **next** system edge raises `sclk`. That delay gives the peripheral a half-period of setup time.

```rust
use koel::prelude::*;

{{#include ../../../koel/examples/spi.rs:design}}
```

All registers use `clk`. Each bit takes two system cycles. A 20 MHz system clock gives a 10 MHz serial clock.

| Phase | CS_N | SCLK | MOSI |
| --- | --- | --- | --- |
| 0 | High | Low | Ignored |
| 1 | Low | Low | Present bit 7 |
| 2 | Low | High | Sample bit 7 |
| 3 | Low | Low | Present bit 6 |
| 4 | Low | High | Sample bit 6 |
| … | Low | … | Continue through bit 1 |
| 15, 16 | Low | Low, then high | Present and sample bit 0 |

Why register both control pins? On the transition from phase 7 to 8, four counter bits change. If they settle at different times, a combinational decoder could briefly see zero and release chip select mid-byte. Registering `next.eq(0)` puts the correct level on `cs_n` as the new phase begins. SCLK rises when we leave an odd phase, so its register samples the low bit of the current phase.

The shift register advances on the edge **leaving** a high phase. That’s the falling edge of SCLK, so MOSI holds the same bit throughout each low/high pair. A `start` pulse while busy is ignored. Holding it high through idle requests another transfer.

## Check the pins

The [test](https://github.com/justanotherbyte/koel/blob/main/koel/examples/spi.rs) sends every byte from 0 to 255 and clears the input immediately after loading it. It pulses `start` again mid-byte to check that the transmitter ignores a busy request. For each of the eight bits it checks SCLK low then high, with MOSI stable and chip select asserted. Finally it checks that both control pins return to idle.

On the last falling edge, chip select rises immediately. Check your peripheral’s hold-time requirement before using this on a board. If it needs extra time, add a final low phase with chip select still asserted.

For a slower clock, use a divided clock enable for the phase, both control pins and the shift register together. Hold `start` and `data` until an enabled idle edge accepts them, or buffer the request.
