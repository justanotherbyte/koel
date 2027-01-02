//! Lower a circuit to btor2, the word-level model checking format.
//!
//! One btor2 step is one rising edge of the circuit's only clock, which does not
//! appear in the model. A register with a reset starts at its reset value; one
//! without starts at any value. An async reset also shows in the register's output
//! on the same step. Reset stays a free input, and every property is
//! ignored on cycles where its reset is high.

use crate::Bits;
use crate::Circuit;
use crate::ir::{NodeId, Op, PropertyKind};
use std::collections::HashMap;
use std::fmt::Write;
use std::path::Path;

/// A btor2 model plus what a witness needs to name its values.
#[derive(Clone, Debug)]
pub struct Btor2 {
    pub text: String,
    /// Name and width of each `input`, in order. A witness's `@k` lines index this.
    pub inputs: Vec<(String, usize)>,
    /// Name of each `state`, in order, and whether it starts at a free value.
    /// A witness's `#k` lines index this.
    pub states: Vec<(String, bool)>,
    /// Property name of each `bad`, in order. A witness's `b<n>` line indexes this.
    pub bads: Vec<String>,
}

/// The model for checking asserts. Top-level assumes constrain every cycle; an
/// assume made inside a nested module is checked as an assert. Covers are left out.
///
/// # Panics
/// Panics if the circuit has more than one clock, an extern module, an inout port, or a ROM
/// file that can't be read.
pub fn emit(circuit: &Circuit) -> Btor2 {
    Emitter::new(circuit).run(None)
}

/// The model for reaching cover point `cover`: a witness for its only `bad` is
/// a run that reaches it. Top-level assumes constrain it as in [`emit`].
pub fn emit_cover(circuit: &Circuit, cover: &str) -> Btor2 {
    Emitter::new(circuit).run(Some(cover))
}

/// The only clock of `circuit`, or `None` if nothing is clocked.
///
/// # Panics
/// Panics on an extern module, or if registers, memories and properties use more than one clock.
pub(crate) fn single_clock(circuit: &Circuit) -> Option<NodeId> {
    let mut clocks: Vec<NodeId> = circuit
        .order
        .iter()
        .map(|&id| circuit.node(id))
        // Comes before the clock count, because the module's name says more.
        .inspect(|n| {
            if let Op::Instance { module, .. } = &n.op {
                panic!(
                    "koel: formal checks can't model extern module `{module}` in `{}`",
                    circuit.name
                )
            }
        })
        .flat_map(|n| n.facts().clocks)
        .collect();
    clocks.sort();
    clocks.dedup();
    if clocks.len() > 1 {
        let names: Vec<_> = clocks.iter().map(|c| circuit.names[c.0].as_str()).collect();
        panic!(
            "koel: formal checks support one clock, `{}` has {}: {}",
            circuit.name,
            clocks.len(),
            names.join(", ")
        );
    }
    clocks.first().copied()
}

/// A btor2 symbol: the name, unless it has characters btor2 can't hold.
fn symbol(name: &str) -> String {
    if !name.is_empty() && name.bytes().all(|b| b.is_ascii_graphic() && b != b';') {
        format!(" {name}")
    } else {
        String::new()
    }
}

struct Emitter<'a> {
    c: &'a Circuit,
    text: String,
    next: usize,
    sorts: HashMap<(usize, usize), usize>,
    ids: Vec<Option<usize>>,
    out: Btor2,
}

impl<'a> Emitter<'a> {
    fn new(c: &'a Circuit) -> Self {
        Emitter {
            c,
            text: String::new(),
            next: 1,
            sorts: HashMap::new(),
            ids: vec![None; c.nodes.len()],
            out: Btor2 {
                text: String::new(),
                inputs: Vec::new(),
                states: Vec::new(),
                bads: Vec::new(),
            },
        }
    }

    /// Append `<id> <line>` and return the id.
    fn line(&mut self, line: std::fmt::Arguments) -> usize {
        let id = self.next;
        self.next += 1;
        let _ = writeln!(self.text, "{id} {line}");
        id
    }

    /// `sort bitvec w`, or `sort array` when `addr` is non-zero.
    fn sort(&mut self, w: usize, addr: usize) -> usize {
        if let Some(&s) = self.sorts.get(&(w, addr)) {
            return s;
        }
        let s = if addr == 0 {
            self.line(format_args!("sort bitvec {w}"))
        } else {
            let (a, d) = (self.sort(addr, 0), self.sort(w, 0));
            self.line(format_args!("sort array {a} {d}"))
        };
        self.sorts.insert((w, addr), s);
        s
    }

    fn bv(&mut self, w: usize) -> usize {
        self.sort(w, 0)
    }

    fn constant(&mut self, w: usize, v: &Bits) -> usize {
        let s = self.bv(w);
        self.line(format_args!("consth {s} {v:x}"))
    }

    /// `op` on `args`, giving a `w`-bit vector.
    fn op(&mut self, op: &str, w: usize, args: &[usize]) -> usize {
        let s = self.bv(w);
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        self.line(format_args!("{op} {s} {}", args.join(" ")))
    }

    fn ext(&mut self, op: &str, x: usize, from: usize, to: usize) -> usize {
        if from == to {
            return x;
        }
        let s = self.bv(to);
        self.line(format_args!("{op} {s} {x} {}", to - from))
    }

    fn id(&self, n: NodeId) -> usize {
        self.ids[n.0].unwrap_or_else(|| {
            panic!(
                "koel: formal: `{}` is a clock used as a value",
                self.c.names[n.0]
            )
        })
    }

    fn run(mut self, cover: Option<&str>) -> Btor2 {
        let c = self.c;
        let clock = single_clock(c);
        if let Some(name) = cover {
            assert!(
                c.order
                    .iter()
                    .any(|&id| matches!(&c.node(id).op, Op::Property { kind: PropertyKind::Cover, name: n, .. } if n == name)),
                "koel: `{}` has no cover point named `{name}`",
                c.name
            );
        }
        let mut storage = Vec::new();
        for &id in &c.order {
            let n = c.node(id);
            let w = n.width;
            let arg = |e: &Self, i: usize| e.id(n.inputs[i]);
            let name = &c.names[id.0];
            let v = match &n.op {
                Op::Input(_) if Some(id) == clock => continue,
                Op::Input(_) => {
                    let s = self.bv(w);
                    self.out.inputs.push((name.clone(), w));
                    self.line(format_args!("input {s}{}", symbol(name)))
                }
                Op::Inout(port) => panic!(
                    "koel: formal checks can't model inout port `{port}` in `{}`",
                    c.name
                ),
                Op::Output(_) => continue,
                Op::Const(v) => self.constant(w, v),
                Op::Add | Op::Sub | Op::And | Op::Or | Op::Xor => {
                    let op = match n.op {
                        Op::Add => "add",
                        Op::Sub => "sub",
                        Op::And => "and",
                        Op::Or => "or",
                        _ => "xor",
                    };
                    let args = [arg(&self, 0), arg(&self, 1)];
                    self.op(op, w, &args)
                }
                Op::Not => {
                    let a = arg(&self, 0);
                    self.op("not", w, &[a])
                }
                Op::Shl(k) | Op::Shr(k) => {
                    // A shift by the width or more gives 0, and `w` always fits in `w` bits.
                    let amount = self.constant(w, &Bits::from((*k).min(w) as u64));
                    let op = if matches!(n.op, Op::Shl(_)) {
                        "sll"
                    } else {
                        "srl"
                    };
                    let a = arg(&self, 0);
                    self.op(op, w, &[a, amount])
                }
                Op::Eq | Op::Lt => {
                    let op = if n.op == Op::Eq { "eq" } else { "ult" };
                    let args = [arg(&self, 0), arg(&self, 1)];
                    self.op(op, 1, &args)
                }
                Op::Mux => {
                    let args = [arg(&self, 0), arg(&self, 1), arg(&self, 2)];
                    self.op("ite", w, &args)
                }
                Op::Concat => {
                    let mut acc = arg(&self, 0);
                    let mut aw = c.node(n.inputs[0]).width;
                    for &i in &n.inputs[1..] {
                        aw += c.node(i).width;
                        let b = self.id(i);
                        acc = self.op("concat", aw, &[acc, b]);
                    }
                    acc
                }
                Op::Select { hi, lo } => {
                    let (s, a) = (self.bv(w), arg(&self, 0));
                    self.line(format_args!("slice {s} {a} {hi} {lo}"))
                }
                Op::BitSelect => {
                    // Shift right by the index at a width that holds both, so an
                    // index past the top gives 0, then take bit 0.
                    let [vw, iw] = [0, 1].map(|i| c.node(n.inputs[i]).width);
                    let m = vw.max(iw);
                    let value = self.ext("uext", arg(&self, 0), vw, m);
                    let index = self.ext("uext", arg(&self, 1), iw, m);
                    let shifted = self.op("srl", m, &[value, index]);
                    let s = self.bv(1);
                    self.line(format_args!("slice {s} {shifted} 0 0"))
                }
                Op::Zext | Op::Sext => {
                    let op = if n.op == Op::Zext { "uext" } else { "sext" };
                    let iw = c.node(n.inputs[0]).width;
                    self.ext(op, arg(&self, 0), iw, w)
                }
                Op::Wire => arg(&self, 0),
                Op::Reg {
                    reset,
                    async_reset,
                    reset_value,
                    ..
                } => {
                    let s = self.bv(w);
                    // btorsim wants an init value defined before its state.
                    let v = reset.map(|_| self.constant(w, reset_value));
                    self.out.states.push((name.clone(), v.is_none()));
                    let q = self.line(format_args!("state {s}{}", symbol(name)));
                    if let Some(v) = v {
                        self.line(format_args!("init {s} {q} {v}"));
                    }
                    storage.push((id, q));
                    match (reset, v) {
                        (Some(rst), Some(v)) if *async_reset => {
                            let rst = self.id(*rst);
                            self.op("ite", w, &[rst, v, q])
                        }
                        _ => q,
                    }
                }
                Op::Mem {
                    clock: Some(_),
                    addr_bits,
                    ..
                } => {
                    let s = self.sort(w, *addr_bits);
                    self.out.states.push((name.clone(), true));
                    let q = self.line(format_args!("state {s}{}", symbol(name)));
                    storage.push((id, q));
                    q
                }
                Op::Mem {
                    clock: None,
                    addr_bits,
                    init,
                } => self.rom(name, w, *addr_bits, init.as_deref().unwrap()),
                Op::MemRead => {
                    let args = [arg(&self, 0), arg(&self, 1)];
                    self.op("read", w, &args)
                }
                Op::Instance { .. } | Op::InstanceOut(_) => {
                    unreachable!("`single_clock` rejects extern modules")
                }
                Op::Property { .. } => {
                    self.property(id, cover);
                    continue;
                }
            };
            self.ids[id.0] = Some(v);
        }
        for (id, state) in storage {
            self.next_state(id, state);
        }
        self.out.text = self.text;
        self.out
    }

    /// `next` for a register or a clocked memory held in `q`.
    fn next_state(&mut self, id: NodeId, q: usize) {
        let n = self.c.node(id);
        let ins: Vec<usize> = n.inputs.iter().map(|&i| self.id(i)).collect();
        match &n.op {
            Op::Reg {
                reset,
                reset_value,
                enable,
                ..
            } => {
                let w = n.width;
                // Reset wins over enable, as in the Verilog emitter.
                let mut d = ins[0];
                if let Some(en) = enable {
                    let en = self.id(*en);
                    d = self.op("ite", w, &[en, d, q]);
                }
                if let Some(rst) = reset {
                    let (rst, v) = (self.id(*rst), self.constant(w, reset_value));
                    d = self.op("ite", w, &[rst, v, d]);
                }
                let s = self.bv(w);
                self.line(format_args!("next {s} {q} {d}"));
            }
            Op::Mem { addr_bits, .. } => {
                let s = self.sort(n.width, *addr_bits);
                let [we, addr, data] = ins[..] else {
                    unreachable!()
                };
                let written = self.line(format_args!("write {s} {q} {addr} {data}"));
                let d = self.line(format_args!("ite {s} {we} {written} {q}"));
                self.line(format_args!("next {s} {q} {d}"));
            }
            _ => unreachable!(),
        }
    }

    /// A ROM: the file's words written over a constant array of unknown contents.
    fn rom(&mut self, name: &str, w: usize, addr_bits: usize, path: &Path) -> usize {
        let words = read_memh(path, w, addr_bits)
            .unwrap_or_else(|e| panic!("koel: ROM file {}: {e}", path.display()));
        let s = self.sort(w, addr_bits);
        self.out.states.push((name.to_string(), true));
        let base = self.line(format_args!("state {s}{}", symbol(name)));
        self.line(format_args!("next {s} {base} {base}"));
        let mut mem = base;
        for (addr, v) in words {
            let a = self.constant(addr_bits, &Bits::from(addr));
            let v = self.constant(w, &v);
            mem = self.line(format_args!("write {s} {mem} {a} {v}"));
        }
        mem
    }

    fn property(&mut self, id: NodeId, cover: Option<&str>) {
        let n = self.c.node(id);
        let Op::Property {
            kind,
            name,
            reset,
            depth,
            ..
        } = &n.op
        else {
            unreachable!()
        };
        let cond = self.id(n.inputs[0]);
        let not_rst = reset.map(|r| {
            let r = self.id(r);
            self.op("not", 1, &[r])
        });
        // A bad state is `cond`, out of reset.
        let bad = |e: &mut Self, cond: usize| {
            let b = match not_rst {
                Some(nr) => e.op("and", 1, &[cond, nr]),
                None => cond,
            };
            e.out.bads.push(name.clone());
            e.line(format_args!("bad {b}{}", symbol(name)));
        };
        match (kind, cover) {
            (PropertyKind::Assume, _) if *depth == 0 => {
                let c = match reset {
                    Some(r) => {
                        let r = self.id(*r);
                        self.op("or", 1, &[cond, r])
                    }
                    None => cond,
                };
                self.line(format_args!("constraint {c}{}", symbol(name)));
            }
            (PropertyKind::Assert | PropertyKind::Assume, None) => {
                let not = self.op("not", 1, &[cond]);
                bad(self, not);
            }
            (PropertyKind::Cover, Some(want)) if name == want => bad(self, cond),
            _ => {}
        }
    }
}

/// The words of a `$readmemh` file as `(address, value)`: hex words separated by
/// white space, `@<hex>` address jumps, and `//` or `/* */` comments.
fn read_memh(path: &Path, w: usize, addr_bits: usize) -> Result<Vec<(u64, Bits)>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let mut clean = String::new();
    let mut rest = text.as_str();
    while let Some(i) = rest.find('/') {
        clean.push_str(&rest[..i]);
        let tail = &rest[i..];
        rest = if tail.starts_with("//") {
            tail.find('\n').map_or("", |j| &tail[j..])
        } else if tail.starts_with("/*") {
            let j = tail.find("*/").ok_or("unclosed /* comment")?;
            clean.push(' ');
            &tail[j + 2..]
        } else {
            return Err("stray `/`".into());
        };
    }
    clean.push_str(rest);
    let hex = |s: &str| -> Result<Bits, String> {
        if s.is_empty() || !s.chars().all(|c| c.is_ascii_hexdigit() || c == '_') {
            return Err(format!(
                "`{s}` is not a hex number (x and z are not supported)"
            ));
        }
        Ok(Bits::from_hex(s))
    };
    let last = crate::ir::mask(addr_bits);
    // u128, so stepping past the last word of a 64-bit address space can't overflow.
    let (mut addr, mut words) = (0u128, Vec::new());
    for tok in clean.split_whitespace() {
        if let Some(a) = tok.strip_prefix('@') {
            addr = hex(a)?
                .to_u64()
                .ok_or_else(|| format!("address @{a} is too large"))?
                .into();
            continue;
        }
        let v = hex(tok)?;
        if v.min_width() > w {
            return Err(format!("word {tok} is wider than {w} bits"));
        }
        if addr > last.into() {
            return Err(format!("address {addr:#x} is past the last word {last:#x}"));
        }
        words.push((addr as u64, v.zext(w)));
        addr += 1;
    }
    Ok(words)
}
