# Verilog and SystemVerilog output

> [!WARNING]
> These docs haven't been written yet. Expect them to be incomplete and likely incorrect.

Both backends implement `HDLTransformer` and return one module as a `String`. You can generate both files from the same circuit.

```rust
use koel::hdl::{HDLTransformer, Verilog, SystemVerilog};

let circuit = counter::circuit();
std::fs::write("counter.v", Verilog.transform(&circuit))?;
std::fs::write("counter.sv", SystemVerilog.transform(&circuit))?;
```

To write several modules, use `write` with an `Output`. `Output::Directory` writes one `<name>.v` or `<name>.sv` per module and a `filelist.f` of relative paths. `Output::File` replaces only the named file with all modules.

Use a dedicated directory for `Output::Directory`. Koel deletes **all files and subdirectories** there before writing the new design. It refuses to clear a symlink, the working directory, or any of its ancestors.

```rust
use koel::hdl::{HDLTransformer, Output, SystemVerilog};

SystemVerilog.write(&[adder, top], Output::Directory("rtl".as_ref()))?;
// rtl/adder.sv, rtl/top.sv, rtl/filelist.f
```

A module name repeated with the same body is written once. The same name with a different body, or a name that is not a plain file name, returns an `InvalidInput` error.

SystemVerilog uses `logic` declarations and `always_ff` blocks. The Verilog-2001 backend is also available as `koel::hdl::verilog::emit(&circuit)`.

For the counter from the [introduction](introduction.md), Verilog output looks like this.

```verilog
{{#include ../../koel/tests/snapshots/examples__counter_verilog.snap:5:}}
```

## Layout of the module

1. The port list. Ports keep the names from the function signature.
2. A `reg` or `wire` declaration per live node.
3. One `assign` per combinational node, in dependency order.
4. One `always @(posedge clk)` block per clock and reset pair.

## Names

- Both backends escape reserved words and punctuation with a leading backslash and a terminating space. Names containing whitespace or non-ASCII characters use the prefix `koel_hex_` followed by the hexadecimal UTF-8 bytes. Names already starting with that prefix are also encoded to avoid collisions.
- Named nodes keep their names. A name that is already taken gets `_1`, `_2`, ... appended. That is why the adder's internal `sum` prints as `sum_1`: the output port owns `sum`.
- Unnamed nodes print as `_t0`, `_t1`, ...

## What is left out

koel drops logic that no output depends on. Input ports stay even when unused, so the module interface matches the function signature.

Identical nodes are merged when they are built: `a + b` written twice produces one adder.
