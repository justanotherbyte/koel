use crate::Circuit;
use crate::ir::{NodeId, Op};
use std::collections::BTreeMap;
use std::fmt::Write;

impl Circuit {
    /// Print the circuit as one Verilog-2001 module.
    pub fn to_verilog(&self) -> String {
        let name = |id: &NodeId| self.names[id.0].as_str();
        let range = |id: &NodeId| format!("[{}:0]", self.node(*id).width - 1);
        let mut v = String::new();

        let ports: Vec<String> = self
            .order
            .iter()
            .filter_map(|id| match self.node(*id).op {
                Op::Input(_) => Some(format!("  input wire {} {}", range(id), name(id))),
                Op::Output(_) => Some(format!("  output wire {} {}", range(id), name(id))),
                _ => None,
            })
            .collect();
        let _ = writeln!(v, "module {} (\n{}\n);", self.name, ports.join(",\n"));

        for id in &self.order {
            match self.node(*id).op {
                Op::Input(_) | Op::Output(_) => {}
                Op::Mem { addr_bits, .. } => {
                    let last = crate::ir::mask(addr_bits);
                    _ = writeln!(v, "  reg {} {} [0:{last}];", range(id), name(id))
                }
                Op::Reg { async_reg, .. } => {
                    let attr = if async_reg { "(* ASYNC_REG = \"TRUE\" *) " } else { "" };
                    _ = writeln!(v, "  {attr}reg {} {};", range(id), name(id))
                }
                _ => _ = writeln!(v, "  wire {} {};", range(id), name(id)),
            }
        }

        for id in &self.order {
            let n = self.node(*id);
            let a = |i: usize| name(&n.inputs[i]);
            let expr = match &n.op {
                Op::Input(_) | Op::Reg { .. } | Op::Mem { .. } => continue,
                Op::MemRead => format!("{}[{}]", a(0), a(1)),
                Op::Const(c) => format!("{}'d{c}", n.width),
                Op::Add => format!("{} + {}", a(0), a(1)),
                Op::Sub => format!("{} - {}", a(0), a(1)),
                Op::And => format!("{} & {}", a(0), a(1)),
                Op::Or => format!("{} | {}", a(0), a(1)),
                Op::Xor => format!("{} ^ {}", a(0), a(1)),
                Op::Not => format!("~{}", a(0)),
                Op::Eq => format!("{} == {}", a(0), a(1)),
                Op::Lt => format!("{} < {}", a(0), a(1)),
                Op::Mux => format!("{} ? {} : {}", a(0), a(1), a(2)),
                Op::Concat => format!("{{{}}}", n.inputs.iter().map(name).collect::<Vec<_>>().join(", ")),
                Op::Select { hi, lo } => format!("{}[{hi}:{lo}]", a(0)),
                Op::Zext | Op::Sext => {
                    let iw = self.node(n.inputs[0]).width;
                    let pad = n.width - iw;
                    match (&n.op, pad) {
                        (_, 0) => a(0).to_string(),
                        (Op::Zext, _) => format!("{{{pad}'d0, {}}}", a(0)),
                        _ => format!("{{{{{pad}{{{}[{}]}}}}, {}}}", a(0), iw - 1, a(0)),
                    }
                }
                Op::Wire | Op::Output(_) => a(0).to_string(),
            };
            let _ = writeln!(v, "  assign {} = {expr};", name(id));
        }

        // One always block per (clock, reset) pair.
        let mut groups: BTreeMap<(NodeId, Option<NodeId>), Vec<NodeId>> = BTreeMap::new();
        for id in &self.order {
            let key = match self.node(*id).op {
                Op::Reg { clock, reset, .. } => (clock, reset),
                Op::Mem { clock, .. } => (clock, None),
                _ => continue,
            };
            groups.entry(key).or_default().push(*id);
        }
        for ((clock, _), regs) in groups {
            let _ = writeln!(v, "  always @(posedge {}) begin", name(&clock));
            for id in regs {
                let n = self.node(id);
                if let Op::Mem { .. } = n.op {
                    let [we, addr, data] = n.inputs[..] else { unreachable!() };
                    _ = writeln!(v, "    if ({}) {}[{}] <= {};", name(&we), name(&id), name(&addr), name(&data));
                    continue;
                }
                let Op::Reg { reset, reset_value, enable, .. } = n.op else { unreachable!() };
                let mut stmt = format!("{} <= {};", name(&id), name(&n.inputs[0]));
                if let Some(en) = enable {
                    stmt = format!("if ({}) {stmt}", name(&en));
                }
                if let Some(rst) = reset {
                    stmt = format!("if ({}) {} <= {}'d{reset_value}; else {stmt}", name(&rst), name(&id), n.width);
                }
                let _ = writeln!(v, "    {stmt}");
            }
            let _ = writeln!(v, "  end");
        }

        v.push_str("endmodule\n");
        v
    }
}
