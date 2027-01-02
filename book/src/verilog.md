# Verilog and SystemVerilog output

Use `Verilog.write` to save a design as Verilog-2001. For SystemVerilog, use `SystemVerilog.write` with the same circuits. Both methods come from the `HDLTransformer` trait.

## Write to a file

Replace `main` in the [cookbook counter](examples/counter.md) with this function. The same circuit supplies both files.

```rust
fn main() -> std::io::Result<()> {
    use koel::hdl::{HDLTransformer, Output, SystemVerilog, Verilog};

    let circuits = [counter::circuit()];
    Verilog.write(&circuits, Output::File("counter.v".as_ref()))?;
    SystemVerilog.write(&circuits, Output::File("counter.sv".as_ref()))
}
```

`Output::File` creates or replaces the named file. Relative paths start in the current working directory. If you pass several circuits, Koel writes their modules in order to the same file. The backend determines the language, so changing the file extension alone won’t switch formats.

## Write one file per module

`Output::Directory` writes one `<name>.v` or `<name>.sv` per circuit and a `filelist.f` of relative paths. Pass `modules()` to get a file for each `#[koel::module]` in the design:

```rust
use koel::hdl::{HDLTransformer, Output, SystemVerilog};

SystemVerilog.write(&twice::modules(), Output::Directory("rtl".as_ref()))?;
// rtl/inc.sv, rtl/twice.sv, rtl/filelist.f
```

With `&[twice::circuit()]` instead, `inc` is inlined and only `twice.sv` is written. [Calling a module from another module](modules.md#calling-a-module-from-another-module) explains the difference.

Use a dedicated directory for `Output::Directory`. Koel deletes **all files and subdirectories** there before writing the new design. It refuses to clear a symlink, the working directory, or any of its ancestors.

A module name repeated with the same body is written once. Reusing a name for different definitions returns an `InvalidInput` error. Directory output also rejects unsafe file names.

## Inspect the generated RTL

SystemVerilog uses `logic` declarations and `always_ff` blocks.

For the [cookbook counter](examples/counter.md), Verilog output looks like this.

```verilog
{{#include ../../koel/tests/snapshots/examples__counter_verilog.snap:5:}}
```

## Layout of the module

1. The port list. Ports keep the names from the function signature.
2. A `reg` or `wire` declaration per live node.
3. One `assign` per combinational node, in dependency order.
4. One `always @(posedge clk)` block per clock and reset pair. Registers with an async reset go in an `always @(posedge clk or posedge rst)` block.

## Names

- Both backends escape reserved words and punctuation with a leading backslash and a terminating space. Names containing whitespace or non-ASCII characters use the prefix `koel_hex_` followed by the hexadecimal UTF-8 bytes. Names already starting with that prefix are also encoded to avoid collisions.
- Named nodes keep their names. A name that is already taken gets `_1`, `_2`, ... appended. That is why the adder's internal `sum` prints as `sum_1`: the output port owns `sum`.
- Unnamed nodes print as `_t0`, `_t1`, ...

## What is left out

Koel keeps all input and inout ports, external instances and the logic needed by outputs, instances and formal properties. The property statements themselves are omitted from the RTL.

Identical nodes are merged when they are built: `a + b` written twice produces one adder.
