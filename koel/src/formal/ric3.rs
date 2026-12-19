//! The rIC3 model checker: <https://github.com/gipsyh/rIC3>.

use super::checker::{Checker, Mode, RawResult};
use crate::sim::{Error, tool_error};
use std::io;
use std::path::Path;
use std::process::Command;

/// rIC3, found on `PATH`. BMC runs `-e bmc --end <depth>`; proofs run `-e ic3`.
pub struct Ric3;

fn command() -> Command {
    let mut cmd = Command::new("rIC3");
    // rIC3 logs progress to stderr at `info` unless told otherwise.
    cmd.env("RUST_LOG", "error");
    cmd
}

fn spawn_error(e: io::Error) -> Error {
    if e.kind() == io::ErrorKind::NotFound {
        Error::new(
            "koel: rIC3 not found on PATH; install it with `cargo +nightly install rIC3` \
             (its build needs meson and the MPFR headers)",
        )
    } else {
        tool_error("rIC3", e)
    }
}

impl Checker for Ric3 {
    const NAME: &'static str = "rIC3";

    fn probe() -> Result<String, Error> {
        let out = command().arg("--version").output().map_err(spawn_error)?;
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    }

    fn supports(_: &Mode) -> bool {
        true
    }

    fn run(model: &Path, mode: &Mode) -> Result<RawResult, Error> {
        let mut cmd = command();
        let depth = match *mode {
            Mode::Bmc { depth } | Mode::Cover { depth } => {
                cmd.args(["-e", "bmc", "--end", &depth.to_string()]);
                Some(depth)
            }
            Mode::Prove => {
                cmd.args(["-e", "ic3"]);
                None
            }
        };
        let out = cmd
            .arg("--witness")
            .arg(model)
            .output()
            .map_err(spawn_error)?;
        let stdout = String::from_utf8_lossy(&out.stdout);
        // Exit codes: 10 unsafe, 20 safe, 30 unknown.
        match (out.status.code(), depth) {
            (Some(10), _) => {
                let witness = stdout.split_once("\nsat\n").map(|(_, w)| w);
                let witness = witness.ok_or_else(|| {
                    Error::new(format!("koel: rIC3 printed no witness:\n{stdout}"))
                })?;
                Ok(RawResult::Unsafe(format!("sat\n{witness}")))
            }
            (Some(20), _) => Ok(RawResult::Safe),
            (Some(30), Some(depth)) => Ok(RawResult::Bounded(depth)),
            (Some(30), None) => Ok(RawResult::Unknown("rIC3 returned UNKNOWN".into())),
            _ => Err(Error::new(format!(
                "koel: `rIC3` failed ({}):\n{}{stdout}",
                out.status,
                String::from_utf8_lossy(&out.stderr)
            ))),
        }
    }
}
