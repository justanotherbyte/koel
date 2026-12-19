//! Read btor2 witnesses, shared by every checker.

use super::btor2::{Btor2, single_clock};
use crate::ir::Op;
use crate::sim::{Dut, Error, Simulator};
use crate::{Bits, Circuit};
use std::collections::BTreeMap;
use std::path::Path;

/// A run of the circuit that a checker found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Trace {
    /// Every input's value on each cycle. A property fails or is reached on the last one.
    pub cycles: Vec<BTreeMap<String, Bits>>,
    /// Start values the checker picked: registers without a reset by name, and
    /// memory words as `name[address]`.
    pub init: BTreeMap<String, Bits>,
}

impl Trace {
    /// Run the trace on simulator `S`, dumping every signal to `vcd`, and return
    /// the `Dut` settled on the last cycle, where the property fails or is reached.
    ///
    /// The checker starts registers that have a reset at their reset value, so the
    /// run starts with one cycle of every reset input high and the other inputs 0.
    /// Simulation can't take the start values in [`init`](Self::init): a trace
    /// that depends on them may not replay.
    pub fn replay<S: Simulator>(
        &self,
        circuit: &Circuit,
        vcd: impl AsRef<Path>,
    ) -> Result<Dut<S>, Error> {
        let mut dut = Dut::<S>::open_vcd(circuit, vcd)?;
        let clock = single_clock(circuit).map(|c| circuit.names[c.0].clone());
        let resets: Vec<_> = circuit
            .order
            .iter()
            .filter_map(|&id| match circuit.node(id).op {
                Op::Reg { reset, .. } => reset,
                ref op => op.property().and_then(|p| p.2),
            })
            .filter(|r| matches!(circuit.node(*r).op, Op::Input(_)))
            .map(|r| circuit.names[r.0].clone())
            .collect();
        let tick = |dut: &mut Dut<S>| match &clock {
            Some(clk) => dut.tick(clk),
            None => dut.eval(),
        };
        if let Some(first) = self.cycles.first() {
            for (name, v) in first {
                let on = resets.contains(name) as u64;
                dut.set(name, Bits::from(on).zext(v.width()));
            }
            tick(&mut dut);
        }
        for (k, cycle) in self.cycles.iter().enumerate() {
            if k > 0 {
                tick(&mut dut);
            }
            for (name, v) in cycle {
                dut.set(name, v.clone());
            }
            dut.eval();
        }
        Ok(dut)
    }
}

fn binary(s: &str) -> Option<Bits> {
    if s.is_empty() || !s.bytes().all(|b| b == b'0' || b == b'1') {
        return None;
    }
    let mut words = vec![0u64; s.len().div_ceil(64)];
    for (i, b) in s.bytes().rev().enumerate() {
        words[i / 64] |= u64::from(b - b'0') << (i % 64);
    }
    Some(Bits::from_words(&words).zext(s.len()))
}

/// Parse a witness for `model`: the index of the `bad` it reaches, and the trace.
/// Inputs a frame leaves out are 0; any value works for them.
pub fn parse(text: &str, model: &Btor2) -> Result<(usize, Trace), Error> {
    let err = |line: &str| Error::new(format!("koel: bad btor2 witness line `{line}`:\n{text}"));
    let mut lines = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with(';'));
    if lines.next() != Some("sat") {
        return Err(err("missing `sat`"));
    }
    let b = lines.next().unwrap_or_default();
    let bad = b
        .strip_prefix('b')
        .and_then(|n| n.parse::<usize>().ok())
        .filter(|&n| n < model.bads.len())
        .ok_or_else(|| err(b))?;
    let mut trace = Trace::default();
    // `#k` state frames after the first hold only checker internals; skip them.
    let mut section = ' ';
    for line in lines {
        if line == "." {
            break;
        }
        if let Some(k) = line.strip_prefix('#') {
            section = if k == "0" { '#' } else { 's' };
            continue;
        }
        if let Some(k) = line.strip_prefix('@') {
            if k.parse() != Ok(trace.cycles.len()) {
                return Err(err(line));
            }
            let zeros = model
                .inputs
                .iter()
                .map(|(n, w)| (n.clone(), Bits::zero(*w)));
            trace.cycles.push(zeros.collect());
            section = '@';
            continue;
        }
        let mut parts = line.split_whitespace();
        let index: usize = parts
            .next()
            .and_then(|i| i.parse().ok())
            .ok_or_else(|| err(line))?;
        let (addr, value) = match (parts.next(), parts.next()) {
            (Some(a), Some(v)) if a.starts_with('[') => (Some(a), v),
            (Some(v), _) => (None, v),
            _ => return Err(err(line)),
        };
        let value = binary(value).ok_or_else(|| err(line))?;
        match section {
            '@' => {
                let (name, _) = model.inputs.get(index).ok_or_else(|| err(line))?;
                trace.cycles.last_mut().unwrap().insert(name.clone(), value);
            }
            '#' => {
                let (name, free) = model.states.get(index).ok_or_else(|| err(line))?;
                if !free {
                    continue;
                }
                let name = match addr {
                    Some(a) => {
                        let a = a.trim_start_matches('[').trim_end_matches(']');
                        let a = binary(a).ok_or_else(|| err(line))?;
                        format!("{name}[{a:#x}]")
                    }
                    None => name.clone(),
                };
                trace.init.insert(name, value);
            }
            's' => {}
            _ => return Err(err(line)),
        }
    }
    Ok((bad, trace))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_frames_and_free_states() {
        let model = Btor2 {
            text: String::new(),
            inputs: vec![("rst".into(), 1), ("en".into(), 1)],
            states: vec![("count".into(), false), ("mem".into(), true)],
            bads: vec!["a".into(), "b".into()],
        };
        let w = "sat\nb1\n#0\n0 00000000\n1 [01] 01001101\n@0\n1 1\n#1\n0 00000001\n@1\n0 1\n.\n";
        let (bad, trace) = parse(w, &model).unwrap();
        assert_eq!(bad, 1);
        assert_eq!(trace.cycles.len(), 2);
        assert_eq!(
            (
                trace.cycles[0]["rst"].clone(),
                trace.cycles[0]["en"].clone()
            ),
            (Bits::zero(1), Bits::from(1u64))
        );
        assert_eq!(trace.cycles[1]["rst"], 1);
        assert_eq!(trace.init.len(), 1);
        assert_eq!(trace.init["mem[0x1]"], 77);
    }
}
