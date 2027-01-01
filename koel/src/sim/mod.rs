//! Run a circuit on an external simulator.
//!
//! [`Dut`] drives one circuit through a [`Simulator`] backend: [`Icarus`] or
//! [`Verilator`]. koel adds no semantics of its own. An unreset register reads
//! X on Icarus and 0 on Verilator, because that is what each simulator does.
//! A formal check ([`crate::formal`]) lets it start at any value.
//!
//! ```no_run
//! use koel::prelude::*;
//!
//! #[koel::module]
//! fn invert(a: Signal<1>) -> Signal<1> {
//!     !a
//! }
//!
//! let mut dut = Dut::<Icarus>::open(&invert::circuit()).unwrap();
//! dut.set("a", 1);
//! dut.eval();
//! assert_eq!(dut.get("out"), 0);
//! ```

mod icarus;
mod verilator;

pub use icarus::Icarus;
pub use verilator::Verilator;

use crate::hdl::identifier::identifier;
use crate::ir::{Op, Value};
use crate::{Bits, Circuit, IntoBits};
use std::collections::HashMap;
use std::fmt;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

/// A simulator backend. Signals are addressed by their id in [`Index`];
/// [`Dut`] does name lookup and width masking once for every backend.
pub trait Simulator: Sized {
    /// Build `circuit` (or load it from the cache) and start a simulation.
    /// With `vcd`, an absolute path, dump every signal there; each `eval` is 1ns.
    fn open(circuit: &Circuit, index: &Index, vcd: Option<&Path>) -> Result<Self, Error>;
    /// Drive input or inout `id`. `value` is already exactly the port's width.
    fn set(&mut self, id: u32, value: &Bits);
    /// Stop driving inout port `id`. Every inout starts released.
    fn release(&mut self, id: u32);
    /// Read signal `id`. `&mut` because a backend may need a round trip to read.
    /// `Known` values may be narrower than the signal; `Dut` widens them.
    fn get(&mut self, id: u32) -> Logic;
    /// Settle combinational logic.
    fn eval(&mut self);
}

/// One signal a backend can read: every live node except memories.
#[derive(Clone, Debug)]
pub struct SignalInfo {
    /// Name as `Dut::get` takes it (`circuit.names`).
    pub name: String,
    /// Identifier as the Verilog emitter prints it, escapes included (`\data-out `).
    pub hdl: String,
    pub width: usize,
    pub input: bool,
    pub inout: bool,
}

impl SignalInfo {
    /// The identifier without Verilog's escape syntax (`data-out`).
    pub fn bare(&self) -> &str {
        match self.hdl.strip_prefix('\\') {
            Some(s) => s.strip_suffix(' ').unwrap_or(s),
            None => &self.hdl,
        }
    }
}

/// Signal ids for one circuit. Ids follow `circuit.order`.
#[derive(Clone, Debug)]
pub struct Index {
    pub module: String,
    pub signals: Vec<SignalInfo>,
    /// Ids of the inputs that clock a register or memory.
    pub clocks: Vec<u32>,
    by_name: HashMap<String, u32>,
}

impl Index {
    pub fn new(circuit: &Circuit) -> Index {
        let mut signals = Vec::new();
        let mut by_name = HashMap::new();
        let mut ids = HashMap::new();
        for &id in &circuit.order {
            let n = circuit.node(id);
            if n.facts().value != Value::Signal {
                continue;
            }
            let name = circuit.names[id.0].clone();
            ids.insert(id, signals.len() as u32);
            by_name.insert(name.clone(), signals.len() as u32);
            signals.push(SignalInfo {
                hdl: identifier(&name).into_owned(),
                name,
                width: n.width,
                input: matches!(n.op, Op::Input(_)),
                inout: matches!(n.op, Op::Inout(_)),
            });
        }
        let mut clocks: Vec<u32> = circuit
            .order
            .iter()
            .map(|&id| circuit.node(id))
            // The Verilog has no properties, so their clocks drive nothing here.
            .filter(|n| !matches!(n.op, Op::Property { .. }))
            .flat_map(|n| n.facts().clocks)
            .filter_map(|clock| ids.get(&clock).copied())
            .filter(|&id| signals[id as usize].input)
            .collect();
        clocks.sort_unstable();
        clocks.dedup();
        Index {
            module: identifier(&circuit.name).into_owned(),
            signals,
            clocks,
            by_name,
        }
    }

    pub fn id(&self, name: &str) -> Option<u32> {
        self.by_name.get(name).copied()
    }
}

/// A value read from a simulator. `Unknown` holds the simulator's own text for
/// a value with X or Z bits, such as Icarus's `xx` or `X1`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Logic {
    Known(Bits),
    Unknown(String),
}

impl Logic {
    pub fn known(&self) -> Option<&Bits> {
        match self {
            Logic::Known(v) => Some(v),
            Logic::Unknown(_) => None,
        }
    }

    /// The value, or a panic if any bit is X or Z.
    #[track_caller]
    pub fn unwrap(self) -> Bits {
        match self {
            Logic::Known(v) => v,
            Logic::Unknown(s) => panic!("koel: value is {s}, not a known number"),
        }
    }

    /// The value as a `u64`, or a panic if any bit is X or Z or it needs more than 64 bits.
    #[track_caller]
    pub fn to_u64(&self) -> u64 {
        match self {
            Logic::Known(v) => v
                .to_u64()
                .unwrap_or_else(|| panic!("koel: {v:#x} does not fit in a u64")),
            Logic::Unknown(s) => panic!("koel: value is {s}, not a known number"),
        }
    }
}

impl PartialEq<u64> for Logic {
    fn eq(&self, other: &u64) -> bool {
        self.known().is_some_and(|v| v == other)
    }
}

impl PartialEq<Bits> for Logic {
    fn eq(&self, other: &Bits) -> bool {
        self.known() == Some(other)
    }
}

impl PartialEq<Logic> for u64 {
    fn eq(&self, other: &Logic) -> bool {
        other == self
    }
}

impl fmt::Display for Logic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Logic::Known(v) => write!(f, "{v:#x}"),
            Logic::Unknown(s) => f.write_str(s),
        }
    }
}

/// Building or starting a simulation failed.
#[derive(Debug)]
pub struct Error(String);

impl Error {
    pub(crate) fn new(message: impl Into<String>) -> Error {
        Error(message.into())
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Error {
        Error(format!("koel: {e}"))
    }
}

/// A circuit running on simulator `S`.
pub struct Dut<S: Simulator> {
    sim: S,
    index: Index,
    circuit: String,
}

impl<S: Simulator> Dut<S> {
    pub fn open(circuit: &Circuit) -> Result<Self, Error> {
        Self::open_with(circuit, None)
    }

    /// [`open`](Self::open), dumping every signal to a VCD file at `path`.
    /// Each [`eval`](Self::eval) advances time by 1ns, so a [`step`](Self::step)
    /// is a 2ns clock period. The file is complete once the `Dut` is dropped.
    pub fn open_vcd(circuit: &Circuit, path: impl AsRef<Path>) -> Result<Self, Error> {
        // The simulator runs in its cache directory, so a relative path would land there.
        let path = std::path::absolute(path)?;
        Self::open_with(circuit, Some(&path))
    }

    /// What `#[koel::test]` calls with the test's path, such as `sim::counts`.
    /// With `KOEL_VCD=1`, [`open_vcd`](Self::open_vcd) to `sim_build/sim/counts/dump.vcd`
    /// in the current directory (the crate root under `cargo test`); else [`open`](Self::open).
    #[doc(hidden)]
    pub fn open_test(circuit: &Circuit, test: &str) -> Result<Self, Error> {
        if std::env::var_os("KOEL_VCD").is_none_or(|v| v.is_empty() || v == "0") {
            return Self::open(circuit);
        }
        let dir: PathBuf = std::iter::once("sim_build")
            .chain(test.split("::"))
            .collect();
        std::fs::create_dir_all(&dir)?;
        Self::open_vcd(circuit, dir.join("dump.vcd"))
    }

    fn open_with(circuit: &Circuit, vcd: Option<&Path>) -> Result<Self, Error> {
        let index = Index::new(circuit);
        Ok(Dut {
            sim: S::open(circuit, &index, vcd)?,
            index,
            circuit: circuit.name.clone(),
        })
    }

    #[track_caller]
    fn lookup(&self, name: &str) -> (u32, &SignalInfo) {
        let id = self
            .index
            .id(name)
            .unwrap_or_else(|| panic!("koel: no signal named `{name}` in `{}`", self.circuit));
        (id, &self.index.signals[id as usize])
    }

    /// Drive an input or inout port with an integer or [`Bits`]. A narrower value is
    /// zero-extended to the port width. An inout stays driven until [`release`](Self::release).
    ///
    /// # Panics
    /// Panics if the value needs more bits than the port has.
    #[track_caller]
    pub fn set(&mut self, input: &str, value: impl IntoBits) {
        let (id, s) = self.lookup(input);
        assert!(
            s.input || s.inout,
            "koel: `{input}` is not an input or inout port"
        );
        let width = s.width;
        let bits = value.into_bits();
        assert!(
            bits.min_width() <= width,
            "koel: `{input}` is {width} bits, {bits:#x} needs {}",
            bits.min_width()
        );
        self.sim.set(id, &bits.zext(width));
    }

    /// Stop driving an inout port, so that only the circuit drives it. Every inout
    /// starts released. A pin that nobody drives reads Z on Icarus and 0 on Verilator.
    #[track_caller]
    pub fn release(&mut self, inout: &str) {
        let (id, s) = self.lookup(inout);
        assert!(s.inout, "koel: `{inout}` is not an inout port");
        self.sim.release(id);
    }

    /// Read any live signal by name: ports, named nodes, `_tN`.
    /// A known value has the signal's width.
    #[track_caller]
    pub fn get(&mut self, name: &str) -> Logic {
        let (id, s) = self.lookup(name);
        let width = s.width;
        match self.sim.get(id) {
            Logic::Known(v) => Logic::Known(v.zext(width)),
            unknown => unknown,
        }
    }

    /// Settle combinational logic.
    pub fn eval(&mut self) {
        self.sim.eval();
    }

    /// One rising edge on `clock`: drive it low, settle, drive it high, settle.
    #[track_caller]
    pub fn tick(&mut self, clock: &str) {
        self.set(clock, 0);
        self.eval();
        self.set(clock, 1);
        self.eval();
    }

    /// [`tick`](Self::tick) on the circuit's only clock.
    #[track_caller]
    pub fn step(&mut self) {
        let [clock] = self.index.clocks[..] else {
            panic!(
                "koel: `step` needs exactly one clock, `{}` has {}; use `tick`",
                self.circuit,
                self.index.clocks.len()
            );
        };
        let name = self.index.signals[clock as usize].name.clone();
        self.tick(&name);
    }

    /// The backend, for anything `Dut` does not wrap.
    pub fn simulator(&mut self) -> &mut S {
        &mut self.sim
    }
}

/// Simulator arguments for every extern module: `-D` flags, then Verilog files.
/// The second value holds the files' contents, for the cache key.
pub(crate) fn extern_sources(circuit: &Circuit) -> Result<(Vec<String>, Vec<u8>), Error> {
    let (mut defines, mut files) = (Vec::new(), Vec::new());
    for id in &circuit.order {
        if let Op::Instance {
            files: f,
            defines: d,
            ..
        } = &circuit.node(*id).op
        {
            // Two instances of one module list the same files; a simulator rejects a
            // module defined twice.
            for d in d.iter().map(|d| format!("-D{d}")) {
                if !defines.contains(&d) {
                    defines.push(d);
                }
            }
            for f in f.iter().map(|f| f.display().to_string()) {
                if !files.contains(&f) {
                    files.push(f);
                }
            }
        }
    }
    let mut key = Vec::new();
    for f in &files {
        let text = std::fs::read(f).map_err(|e| Error::new(format!("koel: {f}: {e}")))?;
        key.extend(text);
    }
    defines.extend(files);
    key.extend(defines.join("\0").bytes());
    Ok((defines, key))
}

/// `<temp>/koel-sim/<kind>-<hash of parts>`.
pub(crate) fn cache_dir(kind: &str, parts: &[&[u8]]) -> PathBuf {
    let mut h = DefaultHasher::new();
    parts.hash(&mut h);
    std::env::temp_dir()
        .join("koel-sim")
        .join(format!("{kind}-{:016x}", h.finish()))
}

/// Run `build` into a fresh directory, then rename it to `dir`. A finished
/// `dir` is never half-written, so parallel tests and processes can share it.
pub(crate) fn build_once(
    dir: &Path,
    build: impl FnOnce(&Path) -> Result<(), Error>,
) -> Result<(), Error> {
    // shortcut: one lock for every build in the process, so two tests never build the
    // same thing twice; key it by `dir` if distinct Verilator builds start to queue.
    static LOCK: Mutex<()> = Mutex::new(());
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    build_once_locked(dir, build)
}

/// [`build_once`] for a build inside another one, which already holds the lock.
pub(crate) fn build_once_locked(
    dir: &Path,
    build: impl FnOnce(&Path) -> Result<(), Error>,
) -> Result<(), Error> {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    if dir.exists() {
        return Ok(());
    }
    let tmp = dir.with_extension(format!(
        "tmp-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp)?;
    let built = build(&tmp).and_then(|()| match std::fs::rename(&tmp, dir) {
        // Another process finished first; keep its copy.
        Err(_) if dir.exists() => Ok(()),
        r => r.map_err(Error::from),
    });
    let _ = std::fs::remove_dir_all(&tmp);
    built
}

/// Run a tool to completion. The error carries its stderr and stdout.
pub(crate) fn run(cmd: &mut Command) -> Result<String, Error> {
    let program = cmd.get_program().to_string_lossy().into_owned();
    let out = cmd.output().map_err(|e| tool_error(&program, e))?;
    if !out.status.success() {
        return Err(Error(format!(
            "koel: `{program}` failed ({}):\n{}{}",
            out.status,
            String::from_utf8_lossy(&out.stderr),
            String::from_utf8_lossy(&out.stdout)
        )));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

pub(crate) fn tool_error(program: &str, e: io::Error) -> Error {
    if e.kind() == io::ErrorKind::NotFound {
        Error(format!("koel: `{program}` not found on PATH"))
    } else {
        Error(format!("koel: cannot run `{program}`: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;

    #[test]
    fn extern_files_listed_once_across_instances() {
        let dir = env!("CARGO_MANIFEST_DIR");
        let [a, b] = [format!("{dir}/Cargo.toml"), format!("{dir}/src/lib.rs")];
        let c = Circuit::build("t", || {
            let i: Signal<1> = input("i");
            for _ in 0..2 {
                let files = [a.as_str(), b.as_str()];
                crate::__private::instance("m", &files, &["X"], 0, &[("i", i.0)], &[]);
            }
        });
        let (args, _) = extern_sources(&c).unwrap();
        assert_eq!(args, ["-DX".to_string(), a, b]);
    }

    #[test]
    fn index_numbers_signals_and_finds_clocks() {
        let c = Circuit::build("t", || {
            let spec = RegSpec::new(input("clk")).reset(input("rst"));
            let d: Signal<4> = input("data-in");
            output("q", reg(&spec, d));
        });
        let index = Index::new(&c);
        let names: Vec<_> = index.signals.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names.len(), c.order.len());
        let clk = index.id("clk").unwrap();
        assert_eq!(index.clocks, [clk]);
        let d = &index.signals[index.id("data-in").unwrap() as usize];
        assert_eq!(
            (d.hdl.as_str(), d.bare(), d.input),
            ("\\data-in ", "data-in", true)
        );
        assert!(!index.signals[index.id("q").unwrap() as usize].input);
    }

    #[test]
    fn logic_compares_with_numbers() {
        assert_eq!(Logic::Known(Bits::from(5u64)), 5);
        assert_eq!(5, Logic::Known(Bits::from(5u64)));
        assert_ne!(Logic::Unknown("x".into()), 0);
        assert_eq!(Logic::Unknown("X1".into()).to_string(), "X1");
    }
}
