use crate::Circuit;
use std::collections::HashMap;
use crate::ir::{NodeId, Op, mask};

/// Cycle-based interpreter over a circuit. Single clock: `step` is one rising edge.
/// Registers start at their reset value. Unwritten memory reads as zero.
pub struct Dut<'a> {
    c: &'a Circuit,
    v: Vec<u64>,
    words: HashMap<(NodeId, u64), u64>,
}

impl<'a> Dut<'a> {
    pub fn new(c: &'a Circuit) -> Self {
        let mut v = vec![0; c.nodes.len()];
        for &id in &c.order {
            if let Op::Reg { ref reset_value, .. } = c.node(id).op {
                v[id.0] = reset_value.to_u64().unwrap();
            }
        }
        let mut dut = Dut { c, v, words: HashMap::new() };
        dut.eval();
        dut
    }

    fn find(&self, name: &str) -> NodeId {
        self.c
            .order
            .iter()
            .copied()
            .find(|id| self.c.names[id.0] == name)
            .unwrap_or_else(|| panic!("koel: no signal named `{name}` in `{}`", self.c.name))
    }

    /// Drive an input port; the value is masked to the port width.
    pub fn set(&mut self, input: &str, value: u64) {
        let id = self.find(input);
        let n = self.c.node(id);
        assert!(matches!(n.op, Op::Input(_)), "koel: `{input}` is not an input port");
        self.v[id.0] = value & mask(n.width);
    }

    /// Read any live signal by its Verilog name (ports, named nodes, `_tN`).
    pub fn get(&self, name: &str) -> u64 {
        self.v[self.find(name).0]
    }

    /// Settle combinational logic.
    pub fn eval(&mut self) {
        for &id in &self.c.order {
            let n = self.c.node(id);
            let a = |i: usize| self.v[n.inputs[i].0];
            let m = mask(n.width);
            let out = match &n.op {
                Op::Input(_) | Op::Reg { .. } | Op::Mem { .. } => continue,
                Op::MemRead => self.words.get(&(n.inputs[0], a(1))).copied().unwrap_or(0),
                Op::Const(c) => c.to_u64().unwrap(),
                Op::Add => a(0).wrapping_add(a(1)) & m,
                Op::Sub => a(0).wrapping_sub(a(1)) & m,
                Op::And => a(0) & a(1),
                Op::Or => a(0) | a(1),
                Op::Xor => a(0) ^ a(1),
                Op::Not => !a(0) & m,
                Op::Eq => (a(0) == a(1)) as u64,
                Op::Lt => (a(0) < a(1)) as u64,
                Op::Mux => if a(0) != 0 { a(1) } else { a(2) },
                Op::Concat => n.inputs.iter().fold(0u64, |acc, i| {
                    acc.checked_shl(self.c.node(*i).width as u32).unwrap_or(0) | self.v[i.0]
                }),
                Op::Select { lo, .. } => (a(0) >> lo) & m,
                Op::Zext | Op::Wire | Op::Output(_) => a(0),
                Op::Sext => {
                    let iw = self.c.node(n.inputs[0]).width;
                    if (a(0) >> (iw - 1)) & 1 == 1 { (a(0) | !mask(iw)) & m } else { a(0) }
                }
            };
            self.v[id.0] = out;
        }
    }

    /// One rising clock edge: settle, update memory and registers, settle again.
    pub fn step(&mut self) {
        self.eval();
        let mut next = Vec::new();
        for &id in &self.c.order {
            let n = self.c.node(id);
            // Read results in v still hold pre-edge values while we commit writes.
            if let Op::Mem { .. } = n.op {
                let [we, addr, data] = n.inputs[..] else { unreachable!() };
                if self.v[we.0] != 0 {
                    self.words.insert((id, self.v[addr.0]), self.v[data.0]);
                }
                continue;
            }
            let Op::Reg { reset, ref reset_value, enable, .. } = n.op else { continue };
            let high = |s: Option<NodeId>, default| s.map_or(default, |s| self.v[s.0] != 0);
            let value = if high(reset, false) {
                reset_value.to_u64().unwrap()
            } else if high(enable, true) {
                self.v[n.inputs[0].0]
            } else {
                self.v[id.0]
            };
            next.push((id, value));
        }
        for (id, value) in next {
            self.v[id.0] = value;
        }
        self.eval();
    }
}
