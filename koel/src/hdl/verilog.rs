use super::HDLTransformer;
use super::identifier::identifier;
use crate::ir::{NodeId, Op, mask};
use crate::{Bits, Circuit};
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt::Display;

/// Verilog-2001 backend.
pub struct Verilog;

impl HDLTransformer for Verilog {
    fn transform(&self, circuit: &Circuit) -> String {
        Dialect {
            net: "wire",
            storage: "reg",
            clocked: "always",
        }
        .emit(circuit)
    }

    fn extension(&self) -> &'static str {
        "v"
    }
}

/// Print the circuit as one Verilog-2001 module.
pub fn emit(circuit: &Circuit) -> String {
    Verilog.transform(circuit)
}

/// The keywords that differ between Verilog and SystemVerilog.
pub(super) struct Dialect {
    pub net: &'static str,
    pub storage: &'static str,
    pub clocked: &'static str,
}

impl Dialect {
    /// Each node adds its lines to the sections of the module, which are joined at the end.
    pub(super) fn emit(self, circuit: &Circuit) -> String {
        let Self {
            net,
            storage,
            clocked,
        } = self;
        let names = circuit.names.iter().map(|n| identifier(n)).collect();
        let cx = Context { circuit, names };
        let conn = |port: &str, id| format!(".{}({})", identifier(port), cx.name(id));

        let mut ports = Vec::new();
        let mut decls = Vec::new();
        let mut assigns = Vec::new();
        let mut instances = Vec::new();
        // Port connections of each instance. Its outputs drive the `InstanceOut` nets.
        let mut conns: BTreeMap<NodeId, Vec<String>> = BTreeMap::new();
        // One always block per clock, reset and kind of reset.
        let mut blocks: BTreeMap<(NodeId, Option<NodeId>, bool), Block> = BTreeMap::new();

        for &id in &circuit.order {
            let n = circuit.node(id);
            let name = cx.name(id);
            let a = |i: usize| cx.name(n.inputs[i]);
            match &n.op {
                // Properties are for formal tools only.
                Op::Property { .. } => {}
                Op::Input(_) => ports.push(format!("  input {}", cx.decl(net, id))),
                Op::Inout(_) => {
                    // A net in both languages, since the outside drives it too.
                    ports.push(format!("  inout {}", cx.decl("wire", id)));
                    if !n.inputs.is_empty() {
                        let (en, value, w) = (a(0), a(1), n.width);
                        assigns.push(format!("  assign {name} = {en} ? {value} : {w}'bz;"));
                    }
                }
                Op::Output(_) => {
                    ports.push(format!("  output {}", cx.decl(net, id)));
                    assigns.push(format!("  assign {name} = {};", cx.expr(id)));
                }
                Op::Instance { module, ports, .. } => {
                    instances.push((id, format!("{} {name}", identifier(module))));
                    let inputs = ports.iter().zip(&n.inputs);
                    conns.insert(id, inputs.map(|(p, &i)| conn(p, i)).collect());
                }
                Op::InstanceOut(port) => {
                    decls.push(format!("  {};", cx.decl(net, id)));
                    conns.entry(n.inputs[0]).or_default().push(conn(port, id));
                }
                Op::Mem {
                    clock,
                    addr_bits,
                    init,
                } => {
                    let last = mask(*addr_bits);
                    decls.push(format!("  {} [0:{last}];", cx.decl(storage, id)));
                    if let Some(path) = init {
                        let path = path.display().to_string();
                        let path = path.replace('\\', "\\\\").replace('"', "\\\"");
                        decls.push(format!("  initial $readmemh(\"{path}\", {name});"));
                    }
                    if let Some(clock) = clock {
                        let write = format!("    if ({}) {name}[{}] <= {};", a(0), a(1), a(2));
                        let block = blocks.entry((*clock, None, false)).or_default();
                        block.clocked.push(write);
                    }
                }
                Op::Reg {
                    clock,
                    reset,
                    async_reset,
                    reset_value,
                    enable,
                    async_reg,
                } => {
                    let attr = if *async_reg {
                        "(* ASYNC_REG = \"TRUE\" *) "
                    } else {
                        ""
                    };
                    decls.push(format!("  {attr}{};", cx.decl(storage, id)));
                    let mut stmt = format!("{name} <= {};", a(0));
                    if let Some(en) = enable {
                        stmt = format!("if ({}) {stmt}", cx.name(*en));
                    }
                    let block = blocks.entry((*clock, *reset, *async_reset)).or_default();
                    if let Some(rst) = reset {
                        let load = format!("{name} <= {};", literal(n.width, reset_value));
                        if *async_reset {
                            block.reset.push(format!("      {load}"));
                            stmt = format!("  {stmt}");
                        } else {
                            stmt = format!("if ({}) {load} else {stmt}", cx.name(*rst));
                        }
                    }
                    block.clocked.push(format!("    {stmt}"));
                }
                _ => {
                    decls.push(format!("  {};", cx.decl(net, id)));
                    assigns.push(format!("  assign {name} = {};", cx.expr(id)));
                }
            }
        }

        // Dead-code elimination drops a submodule's unread outputs. List them unconnected,
        // since Verilator rejects an instance with missing ports.
        for (i, n) in circuit.nodes.iter().enumerate() {
            if let Op::InstanceOut(port) = &n.op
                && circuit.names[i].is_empty()
                && matches!(&circuit.node(n.inputs[0]).op, Op::Instance { files, .. } if files.is_empty())
            {
                let port = format!(".{}()", identifier(port));
                conns.entry(n.inputs[0]).or_default().push(port);
            }
        }

        let module = identifier(&circuit.name);
        let mut lines = vec![format!("module {module} (\n{}\n);", ports.join(",\n"))];
        lines.extend(decls);
        lines.extend(assigns);
        for (id, instance) in instances {
            let conns = conns[&id].join(",\n    ");
            lines.push(format!("  {instance} (\n    {conns}\n  );"));
        }
        for ((clock, reset, async_reset), block) in blocks {
            let clock = cx.name(clock);
            match reset {
                // Synthesis takes an async reset only as one `if` around the whole block.
                Some(rst) if async_reset => {
                    let rst = cx.name(rst);
                    lines.push(format!(
                        "  {clocked} @(posedge {clock} or posedge {rst}) begin"
                    ));
                    lines.push(format!("    if ({rst}) begin"));
                    lines.extend(block.reset);
                    lines.push("    end else begin".into());
                    lines.extend(block.clocked);
                    lines.push("    end".into());
                }
                _ => {
                    lines.push(format!("  {clocked} @(posedge {clock}) begin"));
                    lines.extend(block.clocked);
                }
            }
            lines.push("  end".into());
        }
        lines.push("endmodule\n".into());
        lines.join("\n")
    }
}

/// The statements of one always block.
#[derive(Default)]
struct Block {
    /// Loads of the reset values, for an async reset only.
    reset: Vec<String>,
    clocked: Vec<String>,
}

struct Context<'a> {
    circuit: &'a Circuit,
    /// HDL identifier of each node.
    names: Vec<Cow<'a, str>>,
}

impl Context<'_> {
    fn name(&self, id: NodeId) -> &str {
        &self.names[id.0]
    }

    // One-bit signals are scalars, which have no range and cannot be indexed.
    fn decl(&self, kind: &str, id: NodeId) -> String {
        match self.circuit.node(id).width {
            1 => format!("{kind} {}", self.name(id)),
            w => format!("{kind} [{}:0] {}", w - 1, self.name(id)),
        }
    }

    fn select(&self, id: NodeId, index: impl Display) -> String {
        match self.circuit.node(id).width {
            1 => self.name(id).to_string(),
            _ => format!("{}[{index}]", self.name(id)),
        }
    }

    /// The right-hand side of a combinational node's `assign`.
    fn expr(&self, id: NodeId) -> String {
        let n = self.circuit.node(id);
        let a = |i: usize| self.name(n.inputs[i]);
        let input_width = |i: usize| self.circuit.node(n.inputs[i]).width;
        let binary = |op: &str| format!("{} {op} {}", a(0), a(1));
        // Larger counts also yield zero and may overflow a Verilog integer.
        let shift = |op: &str, k: usize| format!("{} {op} {}", a(0), k.min(n.width));
        match &n.op {
            Op::MemRead => format!("{}[{}]", a(0), a(1)),
            Op::Const(c) => literal(n.width, c),
            Op::Add => binary("+"),
            Op::Sub => binary("-"),
            Op::And => binary("&"),
            Op::Or => binary("|"),
            Op::Xor => binary("^"),
            Op::Eq => binary("=="),
            Op::Lt => binary("<"),
            Op::Shl(k) => shift("<<", *k),
            Op::Shr(k) => shift(">>", *k),
            Op::Not => format!("~{}", a(0)),
            Op::Mux => format!("{} ? {} : {}", a(0), a(1), a(2)),
            Op::Concat => {
                let parts: Vec<&str> = n.inputs.iter().map(|&i| self.name(i)).collect();
                format!("{{{}}}", parts.join(", "))
            }
            Op::Select { hi, lo } => self.select(n.inputs[0], format_args!("{hi}:{lo}")),
            Op::BitSelect => {
                let (w, iw) = (input_width(0), input_width(1));
                // Verilator warns unless the index has exactly the bits `w` needs.
                let need = (w - 1).max(1).ilog2() as usize + 1;
                let index = if iw > need {
                    format!("{}[{}:0]", a(1), need - 1)
                } else {
                    zero_pad(need - iw, a(1))
                };
                let bit = self.select(n.inputs[0], index);
                // Verilog leaves an out-of-range select undefined.
                if mask(iw) >= w as u64 {
                    format!("{} < {iw}'d{w} ? {bit} : 1'd0", a(1))
                } else {
                    bit
                }
            }
            Op::Zext => zero_pad(n.width - input_width(0), a(0)),
            Op::Sext => match n.width - input_width(0) {
                0 => a(0).to_string(),
                pad => {
                    let sign = self.select(n.inputs[0], input_width(0) - 1);
                    format!("{{{{{pad}{{{sign}}}}}, {}}}", a(0))
                }
            },
            Op::Wire | Op::Output(_) => a(0).to_string(),
            Op::Input(_)
            | Op::Inout(_)
            | Op::Reg { .. }
            | Op::Mem { .. }
            | Op::Instance { .. }
            | Op::InstanceOut(_)
            | Op::Property { .. } => unreachable!("koel: {:?} has no expression", n.op),
        }
    }
}

/// `8'd5` while the value fits a `u64`, `512'h...` beyond.
fn literal(width: usize, value: &Bits) -> String {
    match value.to_u64() {
        Some(v) => format!("{width}'d{v}"),
        None => format!("{width}'h{value:x}"),
    }
}

/// `value` with `pad` zero bits above it.
fn zero_pad(pad: usize, value: &str) -> String {
    match pad {
        0 => value.to_string(),
        _ => format!("{{{pad}'d0, {value}}}"),
    }
}
