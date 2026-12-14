# Exploration: running koel tests on Verilator

Status: exploration. Nothing here is implemented in koel. The pipeline below was smoke-tested end to end on 2026-12-13, outside the koel tree, with a scratch Rust driver. See [Smoke test results](#smoke-test-results).

## Target API

```rust
use koel::prelude::*;

#[koel::module]
pub fn counter(clk: Clock, rst: Reset, en: Signal<1>) -> Signal<8> { ... }

#[koel::test(counter)]                 // path to a #[koel::module] item
fn counts(dut: &mut Dut) {
    dut.set("rst", 1);
    dut.tick("clk");
    dut.set("rst", 0);
    dut.set("en", 1);
    for i in 1..=300u64 {
        dut.tick("clk");
        assert_eq!(dut.get("out"), i % 256);
    }
    assert_eq!(dut.get("_t1"), 301 % 256); // internal nodes work too
}

#[koel::test(adder::<4>)]              // generic modules, same syntax as dut!
fn adds(dut: &mut Dut) { ... }
```

`#[koel::test]` expands to a plain `#[test]`:

```rust
#[test]
fn counts() {
    fn body(dut: &mut ::koel::sim::Dut) { /* user body */ }
    let circuit = counter::circuit();
    let mut dut = ::koel::sim::Dut::verilator(&circuit)
        .unwrap_or_else(|e| panic!("koel: {e}"));
    body(&mut dut);
}
```

`Dut` replaces today's interpreter. It has the same surface (`set`, `get`, `eval`) plus `tick(clock)`. `tick` takes a clock name because circuits can have several clock domains. `step()` can stay as a shortcut that panics unless the circuit has exactly one clock. The clock inputs are the nodes referenced by `Op::Reg { clock, .. }` and `Op::Mem`, so the IR already has the information.

## Pipeline

```
Circuit ─► hdl::verilog::emit ─► top.v
       └─► shim.cpp (generated from the port and node list)
                 │
   verilator --cc --public-flat-rw top.v            (C++ codegen only, 0.05 s)
                 │
   g++ -c -fPIC  V<top>__ALL.cpp  shim.cpp          (in parallel, ~0.45 s)
                 │
   g++ -shared  ALL.o shim.o  <cache>/runtime/libverilated.a  ─►  libdut.so
                 │
   dlopen (libloading) ─► Dut
```

`libverilated.a` is built once per Verilator version and flag set, and reused by every circuit. Building it per circuit, as `verilator --build` does, costs 2 s of every cold build. See question 2 below.

The Verilog only exists once the user's Rust code has run, so this can't happen in `build.rs`. It has to happen at test time, behind a cache.

## Smoke test results

Machine: Intel Core i9-14900HX (32 threads), 30 GiB RAM, Ubuntu 24.04, g++ 13.3.0, Verilator 5.051 (`v5.050-236-gcda258cbe`), rustc/cargo 1.92.0, libloading 0.8.9. Wall-clock times, other desktop load present (load average about 1.5).

Inputs: the Verilog for all 7 examples, taken from `koel/tests/snapshots/examples__*_verilog.snap`. `cargo test --test examples` passed first, so the snapshots match the current `koel::hdl::verilog::emit` output. A scratch `gen.py` stands in for koel's shim generator. It parses each `.v` file and writes `shim.cpp`, the Icarus `tb.v`, and a `signals.tsv` index. A scratch cargo project (`drive`, libloading 0.8) loads the libraries and drives them.

### 1. Cold build per example

Command, run in a fresh directory, 3 runs each, `OBJCACHE` empty:

```sh
verilator --cc --public-flat-rw --build -j 0 -CFLAGS -fPIC -Wno-fatal --top-module $top top.v shim.cpp
g++ -shared -o libdut.so -Wl,--whole-archive obj_dir/libV$top.a obj_dir/libverilated.a \
    -Wl,--no-whole-archive -lpthread
```

| Example | verilator step (median) | link (median) |
|---|---|---|
| adder | 2.11 s | 0.045 s |
| counter | 2.13 s | 0.045 s |
| fsm | 2.09 s | 0.042 s |
| memory | 2.10 s | 0.041 s |
| pipeline | 2.09 s | 0.039 s |
| systolic | 2.08 s | 0.045 s |
| uart | 2.08 s | 0.046 s |

The circuit size barely matters. Timing each piece of the uart build alone shows why:

| Piece | Time |
|---|---|
| `verilator --cc` (codegen only) | 0.05 s |
| `g++ -c` of the model (`V<top>__ALL.cpp`) | 0.43 s |
| `g++ -c shim.cpp` | 0.33 s |
| `g++ -c verilated.cpp` | 2.02 s |
| `g++ -c verilated_threads.cpp` | 0.69 s |
| `g++ -c verilated_dpi.cpp` | 0.60 s |

`make -j` runs these in parallel, so `verilated.cpp` alone sets the 2 s critical path.

### 2. Reusing the runtime

Prebuilt runtime: compile `verilated.cpp`, `verilated_dpi.cpp` and `verilated_threads.cpp` once with `-fPIC -Os` into `libverilated.a` (2.6 s, once). Per circuit, run `verilator --cc` without `--build`, compile `ALL.cpp` and `shim.cpp` in parallel, and link against the prebuilt archive.

`OBJCACHE=ccache` (ccache 4.9.1): the unchanged `--build` command, with the cache warmed by one earlier build of a different circuit.

| Example | Cold `--build` + link | Prebuilt runtime (total, median) | ccache, first build of this circuit (verilator + link) |
|---|---|---|---|
| adder | 2.15 s | 0.50 s | (warm-up run: 2.20 s) |
| counter | 2.18 s | 0.51 s | 0.62 s |
| fsm | 2.13 s | 0.53 s | 0.62 s |
| memory | 2.14 s | 0.52 s | 0.60 s |
| pipeline | 2.13 s | 0.53 s | 0.58 s |
| systolic | 2.13 s | 0.58 s | 0.68 s |
| uart | 2.13 s | 0.56 s | 0.68 s |

Both cut a cold build by about 4x, to 0.5 to 0.7 s. ccache rebuilding the same circuit in a new directory takes 0.17 s, but koel's own cache directory already handles that case. Use the prebuilt runtime. It needs no extra tool, and it is slightly faster. What's left is the model and shim compile (about 0.45 s on the critical path), and the circuit's size drives the model part.

### 3. Several libraries in one process, on parallel threads

Three libraries loaded with libloading (`RTLD_LAZY | RTLD_LOCAL`):

- `b/counter/libdut.so`: top `counter`, `_t0 = 8'd1`, built with `--build` (its own `libverilated`)
- `bf/counter3/libdut.so`: top `counter` too, `_t0 = 8'd3`, prebuilt runtime
- `bf/ctr5/libdut.so`: top `ctr5`, `_t0 = 8'd5`, prebuilt runtime

The driver makes 2 models per library and runs all 6 on their own threads for 2,000,000 ticks, asserting `out == (k * step) % 256` after every tick.

No symbol clash. Each library resolves `Verilated::threadContextp` to its own copy (three different addresses), and the two libraries with the same top name `counter` each run their own logic.

The shim from the first draft of this doc deadlocked anyway. With that shim, 24 of 30 runs hung in `koel_free`:

```
#4  VerilatedMutex::lock()
#5  VerilatedContextImp::scopeErase(VerilatedScope const*)
#6  VerilatedScope::~VerilatedScope()
#7  Vcounter__Syms::~Vcounter__Syms()
#10 koel_free ()
```

`~VerilatedScope` (verilated.cpp:4110) erases itself from `Verilated::threadContextp()`, not from its model's context. That is a thread-local. On a thread that never set it, it falls back to `lastContextp()`, the last context constructed anywhere in that `.so`. Two models of one circuit on two threads both pick the second model's context. When that model is freed first, the other's destructor locks a mutex inside freed memory. The same thread-local also routes `$finish`, `$stop` and error state.

The shim now pins the context on every entry point (see [Generated shim](#generated-shim)). With that change, 30 of 30 runs passed.

A second problem showed up while debugging. `VerilatedContext` defaults to `threads = nproc` and starts a worker pool when a model is added. The process had 94 OS threads with 3 models open, all of them idle workers. `ctx.threads(1)` before constructing the model brings that down to 1 thread for the whole process. Without it, `cargo test` running 32 tests would hold about 1,000 idle threads.

### 4. Driving the model from Rust

The `drive` crate (libloading 0.8.9) runs all of this from Rust, with no C driver: `Library::new`, `lib.get::<fn>`, then plain calls through the function pointers. The `Verilated` struct in [Rust side](#rust-side) works as written. `Send` has to be implemented by hand on the wrapper (`unsafe impl Send`), and that is sound only with the context pinning above.

### 5. Does `--public-flat-rw` keep every node?

Yes. For all 7 examples, every name the emitter declared (each port, `reg`, `wire` and `_tN`, constants included) shows up as a `<top>__DOT__<name>` member in `V<top>___024root.h`. None was optimized away. Memory arrays (`reg [7:0] _t0 [0:3]` in `memory`) are members too, as `VlUnpacked`, but the scratch shim skipped them.

Being declared doesn't prove a value is right, so the driver also checked values. It ran the same random stimulus (2,000 cycles, random resets) through Verilator and Icarus and compared every port and node after each input change and after each tick:

| Example | Signals | Values compared | Mismatches |
|---|---|---|---|
| adder | 9 | 18,000 | 0 |
| counter | 7 | 27,997 | 0 |
| fsm | 17 | 67,989 | 0 |
| memory | 7 (+ array) | 27,982 | 0 |
| pipeline | 6 | 23,986 | 0 |
| systolic | 87 | 347,949 | 0 |
| uart | 72 | 287,940 | 0 |

The skipped comparisons are the values Icarus reported as X before the first reset, or before a memory word was written. Verilator reports 0 for those.

Constants such as `_t0 = 8'd1` are assigned during model construction, so they read correctly right away. Combinational nodes (`_t1 = count + _t0`) read 0 until the first `eval()`. The shim now calls `eval()` once inside `koel_new`.

VPI (`--vpi --public-flat-rw`, counter after 5 ticks):

| `vpi_handle_by_name` | Result |
|---|---|
| `TOP.counter._t0` | handle, size 8, value 1 |
| `TOP.counter._t1` | handle, size 8, value 6 |
| `TOP.counter.count` | handle, size 8, value 5 |
| `TOP.counter.out` | handle, size 8, value 5 |
| `TOP.counter.nope` | NULL |
| `counter._t0` (no `TOP.`) | NULL |

Without `--public-flat-rw`, every one of these returns NULL, and the only `counter__DOT__` member left in the root header is `count`.

### 6. Wide ports

The emitter can't produce one today (`MAX_WIDTH = 64` in `koel/src/ir.rs`), so this used a hand-written module in the emitter's style: `input [99:0] a, b`, `wire [99:0] _t0 = a + b`, `output [99:0] sum`.

Ports and nodes are `VlWide<4>`, which is 4 `u32` words, least significant first (`m->a[0]` is bits 31:0). Setting `a` and `b` through `koel_set_words` and reading `sum` and `_t0` through `koel_get_words` gave the right 100-bit sum: words `[00000000, 00000002, deadbef0, 00000008]`. Icarus printed the same value. Unverified: whether Verilator misbehaves when the bits above 99 in the top word are set. Verilator's generated code assumes those bits are zero, so the Rust side should mask the top word on `set`.

### 7. FST tracing

Build: add `--trace-fst` and `-CFLAGS -DKOEL_FST` (the shim's trace functions), and link with `-lz -llz4`. Verilator 5.051's FST writer includes `lz4.h`, so the build fails until `liblz4-dev` is installed. That is a new user dependency.

| counter | No trace | `--trace-fst`, tracing off | `--trace-fst`, dump every tick |
|---|---|---|---|
| cold `--build` | 2.13 s | 2.26 to 2.51 s | same |
| ticks/s | 15.1 M | 13.9 M | 5.7 M |

The 2,000,000-tick trace is 18.7 KB, and `fst2vcd` reads it.

Verilator leaves signals whose names start with `_` out of the trace by default, so the first trace had no `_t0` or `_t1`. `--trace-underscore` brings them back, at no measurable extra cost (5.5 M ticks/s).

### 8. Throughput from Rust

`counter`, `en = 1`, 20,000,000 ticks, each tick being `set(clk,0); eval(); set(clk,1); eval()` through function pointers: 14.6, 15.1 and 15.1 M ticks/s. A `get` costs about 1.8 ns (20 M calls in 0.036 s).

## Generated shim

koel generates this per circuit. Every port and live node gets an index, in `circuit.order` order. Rust only ever sees indices.

```cpp
#include "Vcounter.h"
#include "Vcounter___024root.h"
#include "verilated.h"
#include <cstdint>

struct Koel { VerilatedContext ctx; Vcounter* m; };

// Verilator's scope teardown, $finish and error paths use the thread-local
// Verilated::threadContextp(), which otherwise falls back to the last context built
// in this .so. Without this, two models on two threads deadlock in koel_free.
static inline Koel* pin(void* p) {
    auto* k = (Koel*)p;
    Verilated::threadContextp(&k->ctx);
    return k;
}

extern "C" {
void* koel_new() {
    auto* k = new Koel;     // the VerilatedContext constructor pins itself on this thread
    k->ctx.threads(1);      // default is nproc: a pool of nproc-1 idle workers per model
    k->m = new Vcounter{&k->ctx};
    k->m->eval();           // settle combinational nodes so get() is right before the first eval()
    return k;
}
void koel_free(void* p) { auto* k = pin(p); k->m->final(); delete k->m; delete k; }
void koel_eval(void* p) { pin(p)->m->eval(); }

// Ports up to 64 bits go through a u64. Wider ports use the words path below.
void koel_set(void* p, uint32_t id, uint64_t v) {
    auto* m = ((Koel*)p)->m;
    switch (id) {
        case 0: m->clk = v; break;
        case 1: m->rst = v; break;
        case 2: m->en  = v; break;
    }
}
uint64_t koel_get(void* p, uint32_t id) {
    auto* m = ((Koel*)p)->m;
    auto* r = m->rootp;
    switch (id) {
        case 3: return m->out;
        case 4: return r->counter__DOT__count;
        case 5: return r->counter__DOT___t1;
    }
    return 0;
}

// Wide signals (more than 64 bits) are VlWide<N>, an array of N u32 words, LSB first.
// The caller masks the top word to the signal's width.
void koel_set_words(void* p, uint32_t id, const uint32_t* w, uint32_t n) {
    auto* m = ((Koel*)p)->m;
    switch (id) {
        case 0: for (uint32_t j = 0; j < n && j < 4; j++) m->a[j] = w[j]; break;   // input [99:0] a
    }
}
void koel_get_words(void* p, uint32_t id, uint32_t* w, uint32_t n);             // same shape, reads
}
```

Each `Koel` owns its own `VerilatedContext`, so parallel tests in one `cargo test` process don't share simulator state. That holds only with `pin` on every entry point. Contexts are separate objects, but Verilator code finds the current one through a thread-local (question 3 above). `set` and `get` touch only model fields and don't need it.

## Rust side

```rust
// koel/src/sim/verilator.rs
use libloading::{Library, Symbol};
use std::ffi::c_void;

type New = unsafe extern "C" fn() -> *mut c_void;
type Free = unsafe extern "C" fn(*mut c_void);
type Eval = unsafe extern "C" fn(*mut c_void);
type Set = unsafe extern "C" fn(*mut c_void, u32, u64);
type Get = unsafe extern "C" fn(*mut c_void, u32) -> u64;

pub(crate) struct Verilated {
    model: *mut c_void,
    free: Free,
    eval: Eval,
    set: Set,
    get: Get,
    _lib: Library, // must outlive every fn pointer above
}

// Sound because the shim pins the model's context on every call (koel_eval, koel_free).
unsafe impl Send for Verilated {}

impl Verilated {
    pub fn open(circuit: &Circuit) -> Result<Self, Error> {
        let v = hdl::verilog::emit(circuit);
        let shim = shim::generate(circuit);
        let dir = cache_dir(&v, &shim); // target/koel-sim/<hash of v + shim + verilator --version>
        if !dir.join("libdut.so").exists() {
            build(&dir, &v, &shim)?; // runs verilator + g++, then renames the temp dir into place
        }
        unsafe {
            let lib = Library::new(dir.join("libdut.so"))?;
            let new: Symbol<New> = lib.get(b"koel_new")?;
            Ok(Verilated {
                model: new(),
                free: *lib.get(b"koel_free")?,
                eval: *lib.get(b"koel_eval")?,
                set: *lib.get(b"koel_set")?,
                get: *lib.get(b"koel_get")?,
                _lib: lib,
            })
        }
    }
}

impl Drop for Verilated {
    fn drop(&mut self) { unsafe { (self.free)(self.model) } }
}
```

`Dut` holds the backend plus a name-to-index map built from `circuit.names`:

```rust
pub struct Dut {
    sim: Verilated,
    index: HashMap<String, (u32, usize)>, // name -> (shim id, width)
}

impl Dut {
    pub fn set(&mut self, name: &str, value: u64) {
        let (id, w) = self.lookup(name);
        unsafe { (self.sim.set)(self.sim.model, id, value & mask(w)) }
    }
    pub fn get(&self, name: &str) -> u64 { /* koel_get */ }
    pub fn eval(&mut self) { unsafe { (self.sim.eval)(self.sim.model) } }
    pub fn tick(&mut self, clock: &str) {
        self.set(clock, 0);
        self.eval();
        self.set(clock, 1);
        self.eval();
    }
}
```

## Build command

The runtime is built once per Verilator version and flag set, under the cache directory:

```rust
const RUNTIME: [&str; 3] = ["verilated.cpp", "verilated_dpi.cpp", "verilated_threads.cpp"];

fn cflags(include: &Path) -> Vec<String> {
    vec![format!("-I{}", include.display()), format!("-I{}/vltstd", include.display()),
         "-DVERILATOR=1".into(), "-DVM_TRACE=0".into(), "-DVM_TRACE_FST=0".into(), "-DVM_TRACE_VCD=0".into(),
         "-faligned-new".into(), "-fPIC".into(), "-Os".into(), "-w".into()]
}

fn runtime(cache: &Path) -> Result<PathBuf, Error> {
    let include = verilator_root()?.join("include"); // `verilator --getenv VERILATOR_ROOT`
    let dir = cache.join(format!("runtime-{}", hash(verilator_version()?, cflags(&include))));
    if !dir.join("libverilated.a").exists() {
        // same temp-dir-then-rename dance as below; 2.6 s, once
        // g++ <cflags> -c <include>/<f> for f in RUNTIME (in parallel), then `ar rcs libverilated.a *.o`
    }
    Ok(dir.join("libverilated.a"))
}

fn build(dir: &Path, v: &str, shim: &str, top: &str) -> Result<(), Error> {
    let rt = runtime(dir.parent().unwrap())?;
    let include = verilator_root()?.join("include");
    let tmp = tempdir_in(dir.parent())?; // build here, then rename, so parallel tests never see a half-built lib
    fs::write(tmp.join("top.v"), v)?;
    fs::write(tmp.join("shim.cpp"), shim)?;
    run(Command::new(verilator_bin()?)        // $VERILATOR_ROOT/bin/verilator, or `verilator` on PATH
        .current_dir(&tmp)
        .args(["--cc", "--public-flat-rw", "--top-module", top, "top.v"]))?;
    // obj_dir/V<top>*.cpp -> one ALL.cpp (what verilator_includer does), then compile it and the shim in parallel
    let obj = tmp.join("obj_dir");
    fs::write(obj.join("ALL.cpp"), includes_of(&obj, top)?)?;
    let model = spawn(Command::new("g++").current_dir(&obj).args(cflags(&include)).args(["-I.", "-c", "ALL.cpp"]))?;
    let shim_o = spawn(Command::new("g++").current_dir(&obj).args(cflags(&include)).args(["-I.", "-c", "../shim.cpp"]))?;
    wait(model)?; wait(shim_o)?;
    run(Command::new("g++").current_dir(&obj).args(["-shared", "-o", "../libdut.so", "ALL.o", "shim.o",
        "-Wl,--whole-archive"]).arg(&rt).args(["-Wl,--no-whole-archive", "-lpthread"]))?;
    fs::rename(tmp, dir)?; // if another test got there first, keep theirs
    Ok(())
}
```

Measured: 0.50 to 0.58 s per circuit for the 7 examples, against 2.1 s for `verilator --build`. The flags in `cflags` must match between the runtime and the model. The cache key includes them for that reason.

On failure, `Error` should carry Verilator's stderr and the path to `top.v`, because a Verilator error points at a line in generated code.

## Waveforms

Pass `--trace-fst --trace-underscore` when `KOEL_WAVES=1` is set. Without `--trace-underscore`, Verilator leaves every `_tN` node out of the trace. The shim gets two more functions:

```cpp
void koel_trace_open(void* p, const char* path);   // VerilatedFstC, m->trace(tfp, 99)
void koel_trace_dump(void* p, uint64_t time);      // called from Dut::eval with a time counter
```

Tracing changes the build flags, so it gets its own cache key and its own runtime archive: add `verilated_fst_c.cpp` to `RUNTIME`, build with `-DVM_TRACE=1 -DVM_TRACE_FST=1`, and link with `-lz -llz4`. The FST writer needs `lz4.h`, so users who want waves also need `liblz4-dev` (Debian and Ubuntu package name). Each `koel_new` must call `ctx.traceEverOn(true)` before constructing the model. Output goes to `target/koel-sim/waves/<test name>.fst`.

Measured on `counter` with `verilator --build`: tracing adds up to 0.4 s to a cold build (2.12 to 2.51 s against 2.13 s). Unverified: the cold build time with a prebuilt FST runtime. A traced library runs at 13.9 M ticks/s with tracing off and 5.7 M ticks/s while dumping every tick, against 15.1 M without trace support.

## Costs and risks

- The first run of each distinct circuit costs about 0.5 s with the prebuilt runtime, plus 2.6 s once for the runtime itself. Tests that build a fresh circuit per proptest case, as `tests/ops.rs` does, would pay that for every case. Those tests should reuse one circuit and vary only the inputs.
- Every test using this backend needs Verilator and a C++ compiler. When `verilator` isn't found, `Dut::verilator` should return a clear error that names the install command.
- The member name `counter__DOT___t1` follows Verilator's mangling of `__DOT__` and leading underscores. The shim generator relies on that mangling. If a Verilator release changes it, use VPI (`vpi_handle_by_name("TOP.counter._t1")`, also tested here) instead.
- Each loaded `.so` carries its own copy of the Verilator runtime. With `RTLD_LOCAL` (libloading's default) the copies don't clash, even when two libraries have the same top module name. Measured with 3 libraries and 6 models on 6 threads (question 3).
- Verilator keeps the current context in a thread-local. A shim that doesn't pin it on every call deadlocks or uses freed memory when two models of one circuit run on different threads. Measured at 24 hangs in 30 runs. `pin` in the shim fixes it, and any new shim entry point that calls into Verilator code needs it too.
- A `VerilatedContext` that keeps its default `threads()` starts `nproc - 1` idle worker threads. The shim must call `ctx.threads(1)`.
- Verilator is 2-state. A register read before its first reset returns 0. Icarus returns X for the same read (see the Icarus doc).
- This doesn't work on Windows without MSVC or MinGW changes to the link step.

## Open questions

1. Should `get` panic on widths above 64 bits, or should there be one `get_bits -> Vec<u32>` API for all widths?
2. Cache location: `target/koel-sim` (from `CARGO_TARGET_DIR`) or `$XDG_CACHE_HOME`?
3. Should `#[koel::test]` take `sim = "verilator"` per test, or should a `KOEL_SIM` env var pick the backend for the whole run? The Icarus doc uses the same `Dut`, so either works.
