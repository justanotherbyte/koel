//! Run a model checker on a circuit's properties.

use super::btor2::{self, Btor2};
use super::witness::{self, Trace};
use crate::Circuit;
use crate::ir::{Op, PropertyKind};
use crate::sim::{Error, build_once, cache_dir};
use std::path::Path;

/// What to check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Look for an assert failure in the first `depth` cycles after the start.
    Bmc { depth: usize },
    /// Prove every assert holds on every cycle.
    Prove,
    /// Reach each cover point within `depth` cycles.
    Cover { depth: usize },
}

/// The outcome of one check.
#[derive(Clone, Debug)]
pub enum Verdict {
    /// Holds on every cycle.
    Proven,
    /// Nothing found within this many cycles. Not a proof.
    HoldsTo(usize),
    Fails {
        property: String,
        trace: Trace,
    },
    Reached {
        property: String,
        trace: Trace,
    },
    /// The checker gave up, with its reason.
    Unknown(String),
}

/// What a checker reports for one model.
#[derive(Clone, Debug)]
pub enum RawResult {
    /// No `bad` is reachable.
    Safe,
    /// No `bad` is reachable within this many steps.
    Bounded(usize),
    /// A `bad` is reachable. The btor2 witness text.
    Unsafe(String),
    Unknown(String),
}

/// A model checker that reads btor2, run as an external program.
pub trait Checker {
    const NAME: &'static str;
    /// The checker's version. Part of the cache key.
    fn probe() -> Result<String, Error>;
    fn supports(mode: &Mode) -> bool;
    /// Check the btor2 file `model`. [`Mode::Cover`] models are checked like
    /// [`Mode::Bmc`]: reaching a `bad` reaches the cover point.
    fn run(model: &Path, mode: &Mode) -> Result<RawResult, Error>;
}

/// Check `circuit` with checker `C`. Gives one verdict for [`Mode::Bmc`] and
/// [`Mode::Prove`], and one per cover point, in [`cover_names`] order, for [`Mode::Cover`].
///
/// # Panics
/// Panics if the circuit can't be lowered to btor2; see [`btor2::emit`].
pub fn check<C: Checker>(circuit: &Circuit, mode: &Mode) -> Result<Vec<Verdict>, Error> {
    if !C::supports(mode) {
        return Err(Error::new(format!(
            "koel: {} does not support {mode:?}",
            C::NAME
        )));
    }
    let version = C::probe()?;
    let models = match mode {
        Mode::Cover { .. } => cover_names(circuit)
            .iter()
            .map(|name| btor2::emit_cover(circuit, name))
            .collect(),
        _ => vec![btor2::emit(circuit)],
    };
    models
        .iter()
        .map(|m| run_model::<C>(m, mode, &version))
        .collect()
}

/// The circuit's cover points, in order.
pub fn cover_names(circuit: &Circuit) -> Vec<String> {
    circuit
        .order
        .iter()
        .filter_map(|&id| match &circuit.node(id).op {
            Op::Property {
                kind: PropertyKind::Cover,
                name,
                ..
            } => Some(name.clone()),
            _ => None,
        })
        .collect()
}

fn run_model<C: Checker>(model: &Btor2, mode: &Mode, version: &str) -> Result<Verdict, Error> {
    let key: [&[u8]; 3] = [
        model.text.as_bytes(),
        C::NAME.as_bytes(),
        version.as_bytes(),
    ];
    let dir = cache_dir("formal", &key);
    build_once(&dir, |tmp| {
        Ok(std::fs::write(tmp.join("model.btor2"), &model.text)?)
    })?;
    Ok(match C::run(&dir.join("model.btor2"), mode)? {
        // A bounded run never proves: rIC3 says safe for a model with nothing to check.
        RawResult::Safe => match *mode {
            Mode::Prove => Verdict::Proven,
            Mode::Bmc { depth } | Mode::Cover { depth } => Verdict::HoldsTo(depth),
        },
        RawResult::Bounded(n) => Verdict::HoldsTo(n),
        RawResult::Unknown(why) => Verdict::Unknown(why),
        RawResult::Unsafe(text) => {
            let (bad, trace) = witness::parse(&text, model)?;
            let property = model.bads[bad].clone();
            match mode {
                Mode::Cover { .. } => Verdict::Reached { property, trace },
                _ => Verdict::Fails { property, trace },
            }
        }
    })
}
