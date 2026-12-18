//! Verilator backend: the circuit is verilated into a shared library and
//! loaded into the test process.
//!
//! The Verilator runtime (`verilated.cpp` and friends) is compiled once per
//! Verilator version into the cache. Each circuit then costs one `verilator
//! --cc` run, two C++ compiles in parallel, and a link.

use super::{
    Error, Index, Logic, Simulator, build_once, cache_dir, extern_sources, run, tool_error,
};
use crate::hdl::{HDLTransformer, Output, Verilog};
use crate::{Bits, Circuit};
use libloading::Library;
use std::ffi::{CString, c_char, c_int, c_void};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

const SHIM: &str = include_str!("verilator_shim.cpp");
const RUNTIME: [&str; 4] = [
    "verilated.cpp",
    "verilated_dpi.cpp",
    "verilated_threads.cpp",
    "verilated_vcd_c.cpp",
];

/// `verilator` flags; part of the cache key.
const VERILATE: [&str; 11] = [
    "--cc",
    "--trace",
    "--trace-underscore", // koel's internal nodes are `_tN`
    "--public-flat-rw",
    "--prefix",
    "Vtop",
    "-Mdir",
    "obj_dir",
    "-Wno-fatal",
    "-f",
    "filelist.f",
];

type New = unsafe extern "C" fn(u32, *const c_char) -> *mut c_void;
type Free = unsafe extern "C" fn(*mut c_void);
type Eval = unsafe extern "C" fn(*mut c_void);
type Bind = unsafe extern "C" fn(*mut c_void, u32, *const c_char, c_int, u32) -> c_int;
type Set = unsafe extern "C" fn(*mut c_void, u32, u64);
type Get = unsafe extern "C" fn(*mut c_void, u32) -> u64;
type SetWords = unsafe extern "C" fn(*mut c_void, u32, *const u64);
type GetWords = unsafe extern "C" fn(*mut c_void, u32, *mut u64);

/// A verilated circuit loaded into this process.
pub struct Verilator {
    model: *mut c_void,
    free: Free,
    eval: Eval,
    set: Set,
    get: Get,
    set_words: SetWords,
    get_words: GetWords,
    /// Signal widths by id; over 64 bits takes the word path.
    widths: Vec<usize>,
    // Dropped after `Drop::drop` frees the model; the fn pointers above point into it.
    _lib: Library,
}

// SAFETY: a model is only touched through `&mut self`, and the shim re-points
// Verilator's thread-local context at this model on every call that needs it.
unsafe impl Send for Verilator {}

impl Simulator for Verilator {
    fn open(circuit: &Circuit, index: &Index, vcd: Option<&Path>) -> Result<Self, Error> {
        let tools = Tools::get()?;
        let rtl = Verilog.transform(circuit);
        let (mut externs, key) = extern_sources(circuit)?;
        if !externs.is_empty() {
            // Extern files may hold modules nothing instantiates, and behavioral
            // models may hold delays, which koel's own clock stepping replaces.
            externs.extend([
                "--top-module".into(),
                index.module.clone(),
                "--no-timing".into(),
            ]);
        }
        let dir = cache_dir(
            "verilator",
            &[
                tools.version.as_bytes(),
                SHIM.as_bytes(),
                VERILATE.join(" ").as_bytes(),
                rtl.as_bytes(),
                &key,
            ],
        );
        let runtime = runtime(tools)?;
        build_once(&dir, |tmp| build(tools, &runtime, circuit, &externs, tmp))?;
        let vcd = vcd
            .map(|p| CString::new(p.as_os_str().as_encoded_bytes()))
            .transpose()
            .map_err(|_| Error::new("koel: VCD path contains a NUL byte"))?;

        // SAFETY: the library is our shim built above; the types match its extern "C" functions.
        unsafe {
            let lib = Library::new(dir.join("libdut.so"))
                .map_err(|e| Error::new(format!("koel: cannot load verilated model: {e}")))?;
            let new: New = *lib.get(b"koel_new").map_err(symbol)?;
            let bind: Bind = *lib.get(b"koel_bind").map_err(symbol)?;
            let sim = Verilator {
                free: *lib.get(b"koel_free").map_err(symbol)?,
                eval: *lib.get(b"koel_eval").map_err(symbol)?,
                set: *lib.get(b"koel_set").map_err(symbol)?,
                get: *lib.get(b"koel_get").map_err(symbol)?,
                set_words: *lib.get(b"koel_set_words").map_err(symbol)?,
                get_words: *lib.get(b"koel_get_words").map_err(symbol)?,
                widths: index.signals.iter().map(|s| s.width).collect(),
                model: new(
                    index.signals.len() as u32,
                    vcd.as_ref().map_or(std::ptr::null(), |p| p.as_ptr()),
                ),
                _lib: lib,
            };
            for (id, s) in index.signals.iter().enumerate() {
                let name = CString::new(s.bare()).expect("Verilog identifiers have no NUL");
                let width = s.width as u32;
                if bind(sim.model, id as u32, name.as_ptr(), s.input as c_int, width) != 0 {
                    return Err(Error::new(format!(
                        "koel: Verilator kept no variable for `{}`",
                        s.name
                    )));
                }
            }
            Ok(sim)
        }
    }

    fn set(&mut self, id: u32, value: &Bits) {
        let width = self.widths[id as usize];
        assert_eq!(
            value.width(),
            width,
            "koel: Verilator set needs an exact-width value"
        );
        // SAFETY: `model` is live until drop, and `id` was bound in `open`. `Dut`
        // passes exactly the signal's width, so `words` has the word count the shim reads.
        unsafe {
            if width > 64 {
                (self.set_words)(self.model, id, value.words().as_ptr())
            } else {
                (self.set)(self.model, id, value.words()[0])
            }
        }
    }

    fn get(&mut self, id: u32) -> Logic {
        let width = self.widths[id as usize];
        if width <= 64 {
            // SAFETY: as in `set`.
            return Logic::Known(Bits::from(unsafe { (self.get)(self.model, id) }));
        }
        let mut words = vec![0u64; width.div_ceil(64)];
        // SAFETY: as in `set`; the shim writes `width.div_ceil(64)` words.
        unsafe { (self.get_words)(self.model, id, words.as_mut_ptr()) };
        Logic::Known(Bits::from_words(&words))
    }

    fn eval(&mut self) {
        // SAFETY: `model` is live until drop.
        unsafe { (self.eval)(self.model) }
    }
}

fn symbol(e: libloading::Error) -> Error {
    Error::new(format!("koel: verilated model: {e}"))
}

impl Drop for Verilator {
    fn drop(&mut self) {
        // SAFETY: `model` came from `koel_new` and is freed exactly once.
        unsafe { (self.free)(self.model) }
    }
}

/// Where Verilator is, found once per process.
struct Tools {
    verilator: PathBuf,
    include: PathBuf,
    version: String,
}

impl Tools {
    fn get() -> Result<&'static Tools, Error> {
        static TOOLS: OnceLock<Tools> = OnceLock::new();
        if let Some(t) = TOOLS.get() {
            return Ok(t);
        }
        let verilator = PathBuf::from("verilator");
        let version = run(Command::new(&verilator).arg("--version"))?;
        let root = run(Command::new(&verilator).args(["--getenv", "VERILATOR_ROOT"]))?;
        let tools = Tools {
            include: Path::new(root.trim()).join("include"),
            version: version.trim().to_string(),
            verilator,
        };
        Ok(TOOLS.get_or_init(|| tools))
    }

    /// Flags shared by the runtime and every model; they must match.
    fn cflags(&self) -> Vec<String> {
        let inc = self.include.display();
        [
            format!("-I{inc}"),
            format!("-I{inc}/vltstd"),
            "-DVERILATOR=1".into(),
            // Tracing costs no measurable build or step time while no VCD is open.
            "-DVM_TRACE=1".into(),
            "-DVM_TRACE_FST=0".into(),
            "-DVM_TRACE_VCD=1".into(),
            "-faligned-new".into(),
            "-fPIC".into(),
            "-Os".into(),
            "-w".into(),
        ]
        .into()
    }
}

/// `libverilated.a`, built once per Verilator version and flag set.
fn runtime(tools: &Tools) -> Result<PathBuf, Error> {
    let cflags = tools.cflags();
    let flags = cflags.join(" ");
    let dir = cache_dir(
        "verilator-runtime",
        &[tools.version.as_bytes(), flags.as_bytes()],
    );
    build_once(&dir, |tmp| {
        let jobs = RUNTIME.map(|file| {
            Command::new("g++")
                .current_dir(tmp)
                .args(&cflags)
                .arg("-c")
                .arg(tools.include.join(file))
                .spawn()
                .map_err(|e| tool_error("g++", e))
        });
        for job in jobs {
            let mut child = job?;
            let status = child.wait()?;
            if !status.success() {
                return Err(Error::new(format!(
                    "koel: compiling the Verilator runtime failed ({status})"
                )));
            }
        }
        let objects = RUNTIME.map(|f| f.replace(".cpp", ".o"));
        run(Command::new("ar")
            .current_dir(tmp)
            .args(["rcs", "libverilated.a"])
            .args(&objects))?;
        Ok(())
    })?;
    Ok(dir.join("libverilated.a"))
}

fn build(
    tools: &Tools,
    runtime: &Path,
    circuit: &Circuit,
    externs: &[String],
    tmp: &Path,
) -> Result<(), Error> {
    Verilog.write(std::slice::from_ref(circuit), Output::Directory(tmp))?;
    std::fs::write(tmp.join("shim.cpp"), SHIM)?;
    run(Command::new(&tools.verilator)
        .current_dir(tmp)
        .args(VERILATE)
        .args(externs))?;

    // What `verilator_includer` does in Verilator's own makefile.
    let obj = tmp.join("obj_dir");
    let mut all = String::new();
    let mut sources: Vec<_> = std::fs::read_dir(&obj)?
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|f| f.starts_with("Vtop") && f.ends_with(".cpp"))
        .collect();
    sources.sort();
    for f in sources {
        all.push_str(&format!("#include \"{f}\"\n"));
    }
    std::fs::write(obj.join("koel_all.cpp"), all)?;

    let compile = |src: &str, out: &str| {
        Command::new("g++")
            .current_dir(&obj)
            .args(tools.cflags())
            .args(["-I.", "-c", src, "-o", out])
            .spawn()
            .map_err(|e| tool_error("g++", e))
    };
    let jobs = [
        compile("koel_all.cpp", "koel_all.o")?,
        compile("../shim.cpp", "shim.o")?,
    ];
    for mut job in jobs {
        let status = job.wait()?;
        if !status.success() {
            return Err(Error::new(format!(
                "koel: compiling the verilated model failed ({status})"
            )));
        }
    }
    run(Command::new("g++")
        .current_dir(&obj)
        .args(["-shared", "-o", "../libdut.so", "koel_all.o", "shim.o"])
        .arg("-Wl,--whole-archive")
        .arg(runtime)
        .args(["-Wl,--no-whole-archive", "-lpthread"]))?;
    std::fs::remove_dir_all(&obj)?;
    Ok(())
}
