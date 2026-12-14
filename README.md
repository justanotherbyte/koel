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

## Credits

Koel is built off of my own thoughts and ideas regarding what I think makes a good eDSL. This doesn't mean I don't take inspiration from other popular eDSLs. Most notably:

- [Chisel](https://www.chisel-lang.org/)
- [rHDL](https://github.com/samitbasu/rhdl)
- [HardCaml](https://github.com/janestreet/hardcaml)

If you're interested in eDSLs for hardware design, you should definitely check these out before you try koel.

## License

MIT OR Apache-2.0
