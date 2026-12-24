use super::HDLTransformer;
use crate::Circuit;
use crate::ir::{NodeId, Op};
use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::fmt::Write;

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

// Use the combined keyword set so the same names work in mixed-language builds.
#[rustfmt::skip]
const KEYWORDS: &[&str] = &[
    "accept_on", "alias", "always", "always_comb", "always_ff", "always_latch",
    "and", "assert", "assign", "assume", "automatic", "before",
    "begin", "bind", "bins", "binsof", "bit", "break",
    "buf", "bufif0", "bufif1", "byte", "case", "casex",
    "casez", "cell", "chandle", "checker", "class", "clocking",
    "cmos", "config", "const", "constraint", "context", "continue",
    "cover", "covergroup", "coverpoint", "cross", "deassign", "default",
    "defparam", "design", "disable", "dist", "do", "edge",
    "else", "end", "endcase", "endchecker", "endclass", "endclocking",
    "endconfig", "endfunction", "endgenerate", "endgroup", "endinterface", "endmodule",
    "endpackage", "endprimitive", "endprogram", "endproperty", "endsequence", "endspecify",
    "endtable", "endtask", "enum", "event", "eventually", "expect",
    "export", "extends", "extern", "final", "first_match", "for",
    "force", "foreach", "forever", "fork", "forkjoin", "function",
    "generate", "genvar", "global", "highz0", "highz1", "if",
    "iff", "ifnone", "ignore_bins", "illegal_bins", "implements", "implies",
    "import", "incdir", "include", "initial", "inout", "input",
    "inside", "instance", "int", "integer", "interconnect", "interface",
    "intersect", "join", "join_any", "join_none", "large", "let",
    "liblist", "library", "local", "localparam", "logic", "longint",
    "macromodule", "matches", "medium", "modport", "module", "nand",
    "negedge", "nettype", "new", "nexttime", "nmos", "nor",
    "noshowcancelled", "not", "notif0", "notif1", "null", "or",
    "output", "package", "packed", "parameter", "pmos", "posedge",
    "primitive", "priority", "program", "property", "protected", "pull0",
    "pull1", "pulldown", "pullup", "pulsestyle_ondetect", "pulsestyle_onevent", "pure",
    "rand", "randc", "randcase", "randsequence", "rcmos", "real",
    "realtime", "ref", "reg", "reject_on", "release", "repeat",
    "restrict", "return", "rnmos", "rpmos", "rtran", "rtranif0",
    "rtranif1", "s_always", "s_eventually", "s_nexttime", "s_until", "s_until_with",
    "scalared", "sequence", "shortint", "shortreal", "showcancelled", "signed",
    "small", "soft", "solve", "specify", "specparam", "static", "string",
    "strong", "strong0", "strong1", "struct", "super", "supply0",
    "supply1", "sync_accept_on", "sync_reject_on", "table", "tagged", "task",
    "this", "throughout", "time", "timeprecision", "timeunit", "tran",
    "tranif0", "tranif1", "tri", "tri0", "tri1", "triand",
    "trior", "trireg", "type", "typedef", "union", "unique",
    "unique0", "unsigned", "until", "until_with", "untyped", "use",
    "uwire", "var", "vectored", "virtual", "void", "wait",
    "wait_order", "wand", "weak", "weak0", "weak1", "while",
    "wildcard", "wire", "with", "within", "wor", "xnor",
    "xor",
];

pub(crate) fn identifier(raw: &str) -> Cow<'_, str> {
    // Escaped HDL identifiers cannot contain whitespace or non-ASCII bytes.
    // Encode the prefix itself as well, keeping this mapping one-to-one.
    const PREFIX: &str = "koel_hex_";
    if raw.is_empty() || raw.starts_with(PREFIX) || !raw.bytes().all(|b| b.is_ascii_graphic()) {
        let mut encoded = String::from(PREFIX);
        for byte in raw.bytes() {
            write!(encoded, "{byte:02x}").expect("writing to String cannot fail");
        }
        return Cow::Owned(encoded);
    }
    let simple = matches!(raw.as_bytes()[0], b'a'..=b'z' | b'A'..=b'Z' | b'_')
        && raw
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'$'));
    if simple && KEYWORDS.binary_search(&raw).is_err() {
        Cow::Borrowed(raw)
    } else {
        // The terminating space is part of the escape syntax.
        Cow::Owned(format!("\\{raw} "))
    }
}

/// `8'd5` while the value fits a `u64`, `512'h...` beyond.
fn literal(width: usize, value: &crate::Bits) -> String {
    match value.to_u64() {
        Some(v) => format!("{width}'d{v}"),
        None => format!("{width}'h{value:x}"),
    }
}

// Both dialects share the same expressions and clock grouping.
pub(super) struct Dialect {
    pub net: &'static str,
    pub storage: &'static str,
    pub clocked: &'static str,
}

impl Dialect {
    pub(super) fn emit(self, circuit: &Circuit) -> String {
        let Self {
            net,
            storage,
            clocked,
        } = self;
        let mut names = vec![Cow::Borrowed(""); circuit.nodes.len()];
        for id in &circuit.order {
            names[id.0] = identifier(&circuit.names[id.0]);
        }
        let name = |id: &NodeId| names[id.0].as_ref();
        // One-bit signals are scalars, which have no range and cannot be indexed.
        let decl = |kind: &str, id: &NodeId| match circuit.node(*id).width {
            1 => format!("{kind} {}", name(id)),
            w => format!("{kind} [{}:0] {}", w - 1, name(id)),
        };
        let select = |id: &NodeId, index: &str| match circuit.node(*id).width {
            1 => name(id).to_string(),
            _ => format!("{}[{index}]", name(id)),
        };
        let mut v = String::new();

        let ports: Vec<String> = circuit
            .order
            .iter()
            .filter_map(|id| match circuit.node(*id).op {
                Op::Input(_) => Some(format!("  input {}", decl(net, id))),
                Op::Output(_) => Some(format!("  output {}", decl(net, id))),
                _ => None,
            })
            .collect();
        let _ = writeln!(
            v,
            "module {} (\n{}\n);",
            identifier(&circuit.name),
            ports.join(",\n")
        );

        for id in &circuit.order {
            match circuit.node(*id).op {
                // Properties are for formal tools only.
                Op::Input(_)
                | Op::Output(_)
                | Op::Instance { .. }
                | Op::Assert { .. }
                | Op::Assume { .. }
                | Op::Cover { .. } => {}
                Op::Mem {
                    addr_bits,
                    ref init,
                    ..
                } => {
                    let last = crate::ir::mask(addr_bits);
                    _ = writeln!(v, "  {} [0:{last}];", decl(storage, id));
                    if let Some(path) = init {
                        let path = path.display().to_string();
                        let path = path.replace('\\', "\\\\").replace('"', "\\\"");
                        _ = writeln!(v, "  initial $readmemh(\"{path}\", {});", name(id));
                    }
                }
                Op::Reg { async_reg, .. } => {
                    let attr = if async_reg {
                        "(* ASYNC_REG = \"TRUE\" *) "
                    } else {
                        ""
                    };
                    _ = writeln!(v, "  {attr}{};", decl(storage, id))
                }
                _ => _ = writeln!(v, "  {};", decl(net, id)),
            }
        }

        for id in &circuit.order {
            let n = circuit.node(*id);
            let a = |i: usize| name(&n.inputs[i]);
            let expr = match &n.op {
                Op::Assert { .. } | Op::Assume { .. } | Op::Cover { .. } => continue,
                Op::Input(_)
                | Op::Reg { .. }
                | Op::Mem { .. }
                | Op::Instance { .. }
                | Op::InstanceOut(_) => continue,
                Op::MemRead => format!("{}[{}]", a(0), a(1)),
                Op::Const(c) => literal(n.width, c),
                Op::Add => format!("{} + {}", a(0), a(1)),
                Op::Sub => format!("{} - {}", a(0), a(1)),
                Op::And => format!("{} & {}", a(0), a(1)),
                Op::Or => format!("{} | {}", a(0), a(1)),
                Op::Xor => format!("{} ^ {}", a(0), a(1)),
                // Larger counts also yield zero and may overflow a Verilog integer.
                Op::Shl(k) => format!("{} << {}", a(0), (*k).min(n.width)),
                Op::Shr(k) => format!("{} >> {}", a(0), (*k).min(n.width)),
                Op::Not => format!("~{}", a(0)),
                Op::Eq => format!("{} == {}", a(0), a(1)),
                Op::Lt => format!("{} < {}", a(0), a(1)),
                Op::Mux => format!("{} ? {} : {}", a(0), a(1), a(2)),
                Op::Concat => format!(
                    "{{{}}}",
                    n.inputs.iter().map(name).collect::<Vec<_>>().join(", ")
                ),
                Op::Select { hi, lo } => select(&n.inputs[0], &format!("{hi}:{lo}")),
                Op::BitSelect => {
                    let [w, iw] = [0, 1].map(|i| circuit.node(n.inputs[i]).width);
                    // Verilator warns unless the index has exactly the bits `w` needs.
                    let need = ((w - 1).checked_ilog2().unwrap_or(0) + 1) as usize;
                    let index = match iw.cmp(&need) {
                        Ordering::Less => format!("{{{}'d0, {}}}", need - iw, a(1)),
                        Ordering::Equal => a(1).to_string(),
                        Ordering::Greater => format!("{}[{}:0]", a(1), need - 1),
                    };
                    let bit = select(&n.inputs[0], &index);
                    // Verilog leaves an out-of-range select undefined.
                    if crate::ir::mask(iw) >= w as u64 {
                        format!("{} < {iw}'d{w} ? {bit} : 1'd0", a(1))
                    } else {
                        bit
                    }
                }
                Op::Zext | Op::Sext => {
                    let iw = circuit.node(n.inputs[0]).width;
                    let pad = n.width - iw;
                    match (&n.op, pad) {
                        (_, 0) => a(0).to_string(),
                        (Op::Zext, _) => format!("{{{pad}'d0, {}}}", a(0)),
                        _ => {
                            let sign = select(&n.inputs[0], &(iw - 1).to_string());
                            format!("{{{{{pad}{{{sign}}}}}, {}}}", a(0))
                        }
                    }
                }
                Op::Wire | Op::Output(_) => a(0).to_string(),
            };
            let _ = writeln!(v, "  assign {} = {expr};", name(id));
        }

        // Instances, with their outputs wired straight to the `InstanceOut` nets.
        let mut outs: BTreeMap<NodeId, Vec<String>> = BTreeMap::new();
        for id in &circuit.order {
            let n = circuit.node(*id);
            if let Op::InstanceOut(port) = &n.op {
                let conn = format!(".{}({})", identifier(port), name(id));
                outs.entry(n.inputs[0]).or_default().push(conn);
            }
        }
        for id in &circuit.order {
            let n = circuit.node(*id);
            let Op::Instance { module, ports, .. } = &n.op else {
                continue;
            };
            let mut conns: Vec<String> = ports
                .iter()
                .zip(&n.inputs)
                .map(|(p, i)| format!(".{}({})", identifier(p), name(i)))
                .collect();
            conns.extend(outs.remove(id).unwrap_or_default());
            _ = writeln!(
                v,
                "  {} {} (\n    {}\n  );",
                identifier(module),
                name(id),
                conns.join(",\n    ")
            );
        }

        // One always block per (clock, reset) pair.
        let mut groups: BTreeMap<(NodeId, Option<NodeId>), Vec<NodeId>> = BTreeMap::new();
        for id in &circuit.order {
            let key = match circuit.node(*id).op {
                Op::Reg { clock, reset, .. } => (clock, reset),
                Op::Mem {
                    clock: Some(clock), ..
                } => (clock, None),
                _ => continue,
            };
            groups.entry(key).or_default().push(*id);
        }
        for ((clock, _), regs) in groups {
            let _ = writeln!(v, "  {clocked} @(posedge {}) begin", name(&clock));
            for id in regs {
                let n = circuit.node(id);
                if let Op::Mem { .. } = n.op {
                    let [we, addr, data] = n.inputs[..] else {
                        unreachable!()
                    };
                    _ = writeln!(
                        v,
                        "    if ({}) {}[{}] <= {};",
                        name(&we),
                        name(&id),
                        name(&addr),
                        name(&data)
                    );
                    continue;
                }
                let Op::Reg {
                    reset,
                    ref reset_value,
                    enable,
                    ..
                } = n.op
                else {
                    unreachable!()
                };
                let mut stmt = format!("{} <= {};", name(&id), name(&n.inputs[0]));
                if let Some(en) = enable {
                    stmt = format!("if ({}) {stmt}", name(&en));
                }
                if let Some(rst) = reset {
                    stmt = format!(
                        "if ({}) {} <= {}; else {stmt}",
                        name(&rst),
                        name(&id),
                        literal(n.width, reset_value)
                    );
                }
                let _ = writeln!(v, "    {stmt}");
            }
            let _ = writeln!(v, "  end");
        }

        v.push_str("endmodule\n");
        v
    }
}
