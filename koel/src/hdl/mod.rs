//! Generate HDL from a checked circuit.
//!
//! ```
//! use koel::hdl::{HDLTransformer, SystemVerilog, Verilog};
//! use koel::prelude::*;
//!
//! let circuit = Circuit::build("invert", || {
//!     let a: Signal<1> = input("a");
//!     output("y", !a);
//! });
//! assert!(Verilog.transform(&circuit).contains("output wire"));
//! assert!(SystemVerilog.transform(&circuit).contains("output logic"));
//! ```

use crate::Circuit;
use std::collections::HashMap;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::Path;

pub mod system_verilog;
pub mod verilog;

pub use system_verilog::SystemVerilog;
pub use verilog::Verilog;

/// Where [`HDLTransformer::write`] puts its output.
#[derive(Clone, Copy, Debug)]
pub enum Output<'a> {
    /// Every module in one file.
    File(&'a Path),
    /// One `<module>.<extension>` file per module, plus a `filelist.f` of relative paths.
    /// Use a dedicated directory. Writing removes all existing files and subdirectories.
    Directory(&'a Path),
}

/// A backend that translates a checked circuit into HDL source.
pub trait HDLTransformer {
    fn transform(&self, circuit: &Circuit) -> String;

    /// File extension without the dot, such as `"v"`.
    fn extension(&self) -> &'static str;

    /// Write `circuits` in order. A name repeated with an identical body is written
    /// once; a name repeated with a different body is an `InvalidInput` error.
    fn write(&self, circuits: &[Circuit], out: Output) -> io::Result<()> {
        let mut modules: Vec<(&str, String)> = Vec::new();
        let mut seen: HashMap<&str, usize> = HashMap::new();
        for c in circuits {
            let source = self.transform(c);
            match seen.get(c.name.as_str()) {
                Some(&i) if modules[i].1 == source => {}
                Some(_) => {
                    return Err(io::Error::new(
                        ErrorKind::InvalidInput,
                        format!("koel: two different modules are named `{}`", c.name),
                    ));
                }
                None => {
                    seen.insert(&c.name, modules.len());
                    modules.push((&c.name, source));
                }
            }
        }
        match out {
            Output::File(path) => {
                let sources: Vec<&str> = modules.iter().map(|(_, s)| s.as_str()).collect();
                fs::write(path, sources.join("\n"))
            }
            Output::Directory(dir) => {
                for (name, _) in &modules {
                    // Escaped HDL names may hold `/` or `.`, which would escape `dir`.
                    let safe = !name.is_empty()
                        && !name.starts_with('.')
                        && name.bytes().all(|b| {
                            b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'$' | b'.')
                        });
                    if !safe {
                        return Err(io::Error::new(
                            ErrorKind::InvalidInput,
                            format!("koel: module name `{name}` is not a safe file name"),
                        ));
                    }
                }

                prepare_directory(dir)?;
                let mut filelist = String::new();
                for (name, source) in &modules {
                    let file = format!("{name}.{}", self.extension());
                    fs::write(dir.join(&file), source)?;
                    filelist.push_str(&file);
                    filelist.push('\n');
                }
                fs::write(dir.join("filelist.f"), filelist)
            }
        }
    }
}

fn prepare_directory(dir: &Path) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    if dir.file_name().is_none()
        || dir.components().as_path().symlink_metadata()?.is_symlink()
        || Path::new(".")
            .canonicalize()?
            .starts_with(dir.canonicalize()?)
    {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            format!(
                "koel: refusing to clear output directory `{}`",
                dir.display()
            ),
        ));
    }

    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            fs::remove_dir_all(entry.path())?;
        } else {
            fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}
