//! Module calls that become instances. `#[koel::module]` generates the calls into here.

use crate::Circuit;
use crate::interface::or_out;
use crate::ir::{Op, Raw, with_builder};

/// An instance of a `#[koel::module]` in the module that called it.
pub struct Submodule {
    instance: Raw,
    /// Name and width of every output port.
    outputs: Vec<(String, usize)>,
}

impl Submodule {
    /// Whether a module call here becomes an instance. The top body itself doesn't.
    pub fn is_split() -> bool {
        with_builder(|b| b.submodules.is_some() && !b.top_pending)
    }

    /// Build the called module with `elaborate`, then instantiate it with `inputs`.
    pub fn new(name: &str, inputs: Vec<(String, Raw)>, elaborate: fn()) -> Submodule {
        // Depth 1: repeated property names get a suffix, as they do when inlined.
        let built = Circuit::build_split(name, 1, elaborate);
        let (mut ports, mut raws): (Vec<String>, Vec<Raw>) = inputs.into_iter().unzip();
        let mut outputs = Vec::new();
        with_builder(|b| {
            for n in built.last().iter().flat_map(|c| &c.nodes) {
                match &n.op {
                    // The body declared a port of the top module, such as with `input()`.
                    Op::Input(p) | Op::Inout(p) if !ports.contains(p) => {
                        raws.push(b.push(n.op.clone(), &[], n.width));
                        ports.push(p.clone());
                    }
                    Op::Output(p) => outputs.push((p.clone(), n.width)),
                    _ => {}
                }
            }
            let modules = b.submodules.get_or_insert_default();
            for m in built {
                if !modules.contains(&m) {
                    modules.push(m);
                }
            }
            let op = Op::Instance {
                module: name.into(),
                files: Vec::new(),
                defines: Vec::new(),
                ports,
                clocks: 0,
            };
            let instance = b.push(op, &raws, 0);
            b.node_mut(instance).name = Some(format!("u_{name}"));
            Submodule { instance, outputs }
        })
    }

    /// The output port `name`. A bare return is `out`, and stays unnamed so the
    /// caller's `let` can name it.
    pub(crate) fn output(&self, name: &str, width: usize) -> Raw {
        with_builder(|b| {
            let port = or_out(name);
            let out = b.push(Op::InstanceOut(port.into()), &[self.instance], width);
            b.node_mut(out).name = (!name.is_empty()).then(|| name.into());
            out
        })
    }

    /// Pass on the ports the body declared with `output()`, which belong to the top
    /// module. Call after `output` has read every port the module returns.
    pub fn forward_outputs(self) {
        with_builder(|b| {
            let id = b.own(self.instance);
            for (port, width) in self.outputs {
                let op = Op::InstanceOut(port.clone());
                let returned = b.nodes[id.0..]
                    .iter()
                    .any(|n| n.op == op && n.inputs[..] == [id]);
                if !returned {
                    let out = b.push(op, &[self.instance], width);
                    b.push(Op::Output(port), &[out], width);
                }
            }
        });
    }
}
