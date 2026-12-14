# Exploration: running koel tests on Icarus Verilog

Status: exploration. Nothing here is implemented in koel. The testbench and the Rust side were smoke-tested on 2026-12-13 with Icarus Verilog 12.0, outside the koel tree. The test found one bug in the first draft: the `$fscanf` format. See [Smoke test results](#smoke-test-results).

## Target API

The same as the Verilator doc. Only the backend behind `Dut` changes.

```rust
#[koel::test(counter)]
fn counts(dut: &mut Dut) {
    dut.set("rst", 1);
    dut.tick("clk");
    dut.set("rst", 0);
    dut.set("en", 1);
    dut.tick("clk");
    assert_eq!(dut.get("out"), 1);
    assert_eq!(dut.get("_t1"), 2);
}
```

Expansion:

```rust
#[test]
fn counts() {
    fn body(dut: &mut ::koel::sim::Dut) { /* user body */ }
    let circuit = counter::circuit();
    let mut dut = ::koel::sim::Dut::icarus(&circuit)
        .unwrap_or_else(|e| panic!("koel: {e}"));
    body(&mut dut);
}
```

## How Rust drives Icarus

Icarus runs as a separate process (`vvp`) and can't be loaded as a library. There are two ways to control it from a test.

**A. Command-loop testbench (recommended).** koel generates a Verilog testbench that reads commands from stdin and prints replies to stdout. The Rust side spawns `vvp` with piped stdin and stdout. There is no C code and no VPI.

**B. VPI module.** This is what cocotb does. A shared library loaded with `vvp -M <dir> -m koel_vpi` takes over the simulation and serves commands over a socket. It needs a prebuilt `cdylib` that the test process can find, a socket protocol, and VPI callbacks to advance time. The only gain over A is looking up signals by name at run time, and koel already knows every name when it generates the testbench.

The rest of this doc covers A.

## Pipeline

```
Circuit ─► hdl::verilog::emit ─► top.v
       └─► testbench generator ─► tb.v
                 │
   iverilog -g2005 -o sim.vvp top.v tb.v      (cached by hash)
                 │
   spawn `vvp -n sim.vvp`, piped stdin and stdout ─► Dut
```

`iverilog` compiles to a bytecode file, with no C++ step. A cache miss costs 10 to 14 ms for the koel examples, against 0.5 s for Verilator with a prebuilt runtime and 2.1 s without. Use `hdl::Verilog`, not `hdl::SystemVerilog`, because Icarus only partly supports SystemVerilog.

## Generated testbench

Every port and live node gets an index, in `circuit.order` order.

```verilog
`timescale 1ns/1ns
module koel_tb;
  reg  [0:0] clk = 0;
  reg  [0:0] rst = 0;
  reg  [0:0] en  = 0;
  wire [7:0] out;

  counter dut (.clk(clk), .rst(rst), .en(en), .out(out));

  // 32'h8000_0000 is STDIN in IEEE 1364-2005 file I/O.
  integer stdin = 32'h8000_0000;
  integer r, id;
  reg [8*8-1:0] cmd;
  reg [63:0] val;      // widest port; generated per circuit

  initial begin
    forever begin
      r = $fscanf(stdin, "%s %d %h", cmd, id, val);  // no trailing \n: see below
      if (r <= 0) $finish;             // EOF: the Rust side dropped the Dut
      case (cmd)
        "set": case (id)
          0: clk = val;
          1: rst = val;
          2: en  = val;
        endcase
        "eval": #1;                    // let continuous assigns settle
        "get": begin
          case (id)
            3: $display("%h", out);
            4: $display("%h", dut.count);   // internal nodes by hierarchical name
            5: $display("%h", dut._t1);
          endcase
          $fflush;
        end
      endcase
    end
  end
endmodule
```

Every command line has the same three fields (`set 1 1`, `eval 0 0`, `get 3 0`), so one `$fscanf` format parses them all.

The format must not end in `\n`. Whitespace in a scanf format skips all whitespace up to the next non-blank character, so `"%s %d %h\n"` keeps reading after `get 3 0\n` until the *next* command arrives. The Rust side is waiting for the `get` reply, so both sides block. That is how the first draft of this testbench hung. Without the `\n`, the leading `%s` of the next call skips the leftover newline.

`tick` is two `set`s and two `eval`s from the Rust side, so the testbench needs no special clock code:

```
set 0 0
eval 0 0
set 0 1
eval 0 0
```

## Rust side

```rust
// koel/src/sim/icarus.rs
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

pub(crate) struct Icarus {
    child: Child,
    tx: Option<BufWriter<ChildStdin>>, // None once dropped, so vvp sees EOF
    rx: BufReader<ChildStdout>,
}

impl Icarus {
    pub fn open(circuit: &Circuit) -> Result<Self, Error> {
        let v = hdl::verilog::emit(circuit);
        let tb = testbench::generate(circuit);
        let dir = cache_dir(&v, &tb); // target/koel-sim/<hash of v + tb + iverilog -V>
        let vvp = dir.join("sim.vvp");
        if !vvp.exists() {
            run(Command::new("iverilog")
                .args(["-g2005", "-o"]).arg(&vvp)
                .arg(dir.join("top.v")).arg(dir.join("tb.v")))?;
        }
        let mut child = Command::new("vvp")
            .arg("-n").arg(&vvp)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        Ok(Icarus {
            tx: Some(BufWriter::new(child.stdin.take().unwrap())),
            rx: BufReader::new(child.stdout.take().unwrap()),
            child,
        })
    }

    fn send(&mut self, cmd: &str, id: u32, val: u64) {
        writeln!(self.tx.as_mut().unwrap(), "{cmd} {id} {val:x}").expect("koel: vvp exited");
    }

    pub fn set(&mut self, id: u32, val: u64) { self.send("set", id, val) }
    pub fn eval(&mut self) { self.send("eval", 0, 0) }

    pub fn get(&mut self, id: u32) -> Logic {
        self.send("get", id, 0);
        self.tx.as_mut().unwrap().flush().unwrap(); // set and eval stay buffered until a get needs a reply
        let mut line = String::new();
        self.rx.read_line(&mut line).expect("koel: vvp exited");
        Logic::parse_hex(line.trim()) // "2a", "xx", "z1", "X1": see X and Z below
    }
}

impl Drop for Icarus {
    fn drop(&mut self) {
        // Closing stdin makes $fscanf hit EOF, and the testbench calls $finish.
        drop(self.tx.take()); // flushes, then closes the pipe
        let _ = self.child.wait();
    }
}
```

`set` and `eval` don't wait for a reply, so a run of them costs one buffered write. Only `get` pays for a round trip through the pipe.

## X and Z

Icarus is 4-state, and Verilator only has 2 states. `%h` prints one character per 4 bits, padded to the full width. Measured on Icarus 12.0:

| Value | `%h` |
|---|---|
| `reg [7:0]` never assigned | `xx` |
| `8'bzzzz_zzzz` | `zz` |
| `8'bxxxx_0001` | `x1` |
| `8'bzzzz_0001` | `z1` |
| `8'b0x00_0001` (one X bit in a digit) | `X1` |
| `8'b0z00_0001` (one Z bit in a digit) | `Z1` |
| `8'b0z0x_0001` (X and Z in one digit) | `X1` |
| `8'd5` | `05` |

Lowercase means the whole digit is unknown, and uppercase means only some of its bits are. The parser has to check for `x`, `z`, `X` and `Z`.

On `counter` before any reset, `get` returned `out=xx count=xx _t1=xx` and `_t0=01`, so a register read before its first reset does print `x`. Verilator returns 0 for the same reads.

koel passes the simulator's value through as-is and adds no X policy of its own. `get` returns a value that can hold X and Z. It compares equal to a `u64` only when every bit is known:

```rust
pub enum Logic { Known(u64), Unknown { text: String } } // text is the raw %h output, e.g. "x1"

impl PartialEq<u64> for Logic {
    fn eq(&self, other: &u64) -> bool { matches!(self, Logic::Known(v) if v == other) }
}

assert_eq!(dut.get("out"), 5); // on an unreset register, fails and prints Unknown { text: "xx" }
```

Verilator never produces `Unknown`, so the same test code runs on both. Whether a value is X is the simulator's semantics. Users pick the simulator and own its behavior.

## Wide values

`%h` prints every width, so widths above 64 bits only need `reg [W-1:0] val` sized to the widest port and a `Vec<u32>` or `u128` parse on the Rust side. Verified with a hand-written 100-bit adder (koel's IR caps widths at 64 today): `set` of two 100-bit hex values over stdin, then `get` of `sum` and the internal `_t0`, both returned `8deadbef00000000200000000`, the same 25-digit value Verilator gave. A single X bit in a 100-bit value prints as one `X` digit (`f00000000000X000000000001`).

## Waveforms

When `KOEL_WAVES=1` is set, add this to the testbench (unverified: not run in the smoke test):

```verilog
initial begin $dumpfile("<path>.vcd"); $dumpvars(0, dut); end
```

## Costs and risks

- `$fscanf` on the `32'h8000_0000` STDIN descriptor works on a pipe. It blocks for each command and answers each `get` right away, as long as the format has no trailing `\n`. The named-pipe and VPI fallbacks weren't needed, so they weren't tested.
- Each command is a line of text and each `get` is a pipe round trip. Measured: 230k ticks/s with `set`/`eval` buffered, and 150k to 170k `get` round trips/s (6 to 7 µs each). That's about 65x slower per tick than Verilator, which is fine for unit tests. Long runs belong on Verilator.
- Spawning `vvp` and answering the first `get` takes 3 to 5 ms per test.
- Each test gets its own `vvp` process, so parallel tests share no state.
- Hierarchical references like `dut._t1` depend on the emitter's names staying valid Verilog identifiers. The emitter already escapes keywords, so the testbench generator should reuse `circuit.names`. All `_tN` and named nodes of the 7 examples read back through `dut.<name>`.
- Users need `iverilog` and `vvp` on `PATH`, and nothing else (`apt-get install iverilog` on Ubuntu 24.04 gives 12.0).
- Results can differ between backends where the simulators differ, for example an unreset register reads X on Icarus and 0 on Verilator. koel doesn't hide or normalize that.

## Smoke test results

Machine: Intel Core i9-14900HX (32 threads), 30 GiB RAM, Ubuntu 24.04, Icarus Verilog 12.0 (stable) from apt, rustc 1.92.0. Wall-clock times.

Inputs: Verilog for the 7 examples from `koel/tests/snapshots/examples__*_verilog.snap`, which `cargo test --test examples` confirmed matches the current emitter. A scratch generator wrote `tb.v` in the shape above for each one. A scratch Rust program implements the `Icarus` struct above (spawn `vvp -n sim.vvp`, `BufWriter` on stdin, `BufReader` on stdout).

### 1. Command loop over stdin

Works, after removing the trailing `\n` from the format string (see [Generated testbench](#generated-testbench)). With the `\n`, a shell pipe that ends in EOF still produced every answer, but the interactive Rust driver hung on its first `get`.

### 2. Compile time

`iverilog -g2005 -o sim.vvp top.v tb.v`, 5 runs each:

| Example | Median |
|---|---|
| adder | 11 ms |
| counter | 11 ms |
| fsm | 11 ms |
| memory | 11 ms |
| pipeline | 11 ms |
| systolic | 14 ms |
| uart | 13 ms |

All 7 testbenches compiled with no warnings.

### 3. Throughput (counter)

Ticks sent as 4 buffered lines each (`set clk 0`, `eval`, `set clk 1`, `eval`), with one `get` at the end to wait for `vvp`. Three runs:

| | Run 1 | Run 2 | Run 3 |
|---|---|---|---|
| 200,000 ticks | 227k ticks/s | 234k ticks/s | 231k ticks/s |
| 50,000 `get` round trips | 167k/s (6.0 µs) | 151k/s (6.6 µs) | 152k/s (6.6 µs) |

### 4. Internal nodes and X

Every port and node of all 7 examples was read through `dut.<name>` and compared with Verilator on the same random stimulus (2,000 cycles each, about 800,000 values in total). There were 0 mismatches. The only values skipped were X values, all of them before the first reset or from unwritten memory words. See [X and Z](#x-and-z) for how they print.

### 5. Wide port

A 100-bit port round-trips through `%h` in both directions. See [Wide values](#wide-values).

### 6. Fallbacks

Not needed, since stdin works. Neither a named pipe nor VPI was tested.

## Verilator and Icarus compared

All numbers measured on the machine above.

| | Verilator | Icarus |
|---|---|---|
| Cold build per circuit | 0.50 to 0.58 s with a prebuilt runtime (2.6 s once); 2.1 s with `--build` | 11 to 14 ms |
| Speed (counter) | 15 M ticks/s, `get` about 2 ns | 230k ticks/s, `get` 6 to 7 µs |
| X/Z | no, unreset registers read 0 | yes, `xx`, `X1` and so on |
| Internal nodes | `rootp` members, all kept with `--public-flat-rw` | hierarchical refs in the testbench, all work |
| Waves | FST, needs `--trace-underscore` and `liblz4-dev` | VCD (unverified) |
| Dependencies | verilator, C++ compiler | iverilog |

Icarus suits many small circuits and X checks. Its compile step is 40x faster than Verilator's best case, so a run of many distinct short tests finishes sooner on Icarus. Verilator suits long runs. Its extra 0.5 s build per circuit equals about 115,000 Icarus ticks (4.3 µs each), so past that many ticks on one circuit, Verilator finishes first. Both fit behind the same `Dut` API.
