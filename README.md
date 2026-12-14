# ![koel](.github/banner.png)

koel is an eDSL for writing Rust that describes hardware. You build a circuit in Rust, then emit Verilog or simulate it.

> **Heavily alpha.** This is an MVP. I'll be changing the API all the time until I land on one I like, so expect breaking changes in every release.

```rust
use koel::prelude::*;

#[koel::module]
pub fn counter(clk: Clock, rst: Reset, en: Signal<1>) -> Signal<8> {
    let spec = RegSpec::new(clk).reset(rst);
    reg_fb(&spec, |q: Signal<8>| q + 1).enable(en)
}

fn main() {
    print!("{}", koel::hdl::verilog::emit(&counter::circuit()));
}
```

More examples are in [`koel/examples`](koel/examples).

## License

MIT OR Apache-2.0
