//! Circuit IR: an arena of nodes, built through a thread-local builder stack.

use crate::{Bits, Circuit};
use smallvec::{SmallVec, smallvec};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Memories are indexed by a `u64` address.
pub const MAX_ADDR_BITS: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeId(pub usize);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CircuitId(usize);

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Op {
    Input(String),
    /// A bidirectional port. inputs: `[enable, value]`, or none if never driven.
    Inout(String),
    Const(Bits),
    Add,
    Sub,
    And,
    Or,
    Xor,
    /// Logical left shift by a constant number of bits.
    Shl(usize),
    /// Logical right shift by a constant number of bits.
    Shr(usize),
    Not,
    Eq,
    Lt,
    /// inputs: `[sel, a, b]`, yields `a` when `sel` is 1.
    Mux,
    /// inputs: most significant first.
    Concat,
    Select {
        hi: usize,
        lo: usize,
    },
    /// inputs: `[value, index]`, yields bit `index` of `value`, or 0 past the top.
    BitSelect,
    Zext,
    Sext,
    /// inputs: `[d]` once assigned. Active-high reset.
    Reg {
        clock: NodeId,
        reset: Option<NodeId>,
        /// The reset acts at once instead of on the clock edge.
        async_reset: bool,
        reset_value: Bits,
        enable: Option<NodeId>,
        async_reg: bool,
    },
    /// inputs: `[d]` once assigned.
    Wire,
    /// inputs: [write enable, address, data] once connected.
    /// A ROM has no clock, no inputs, and an `init` file.
    Mem {
        clock: Option<NodeId>,
        addr_bits: usize,
        /// Absolute path of a `$readmemh` file. koel never reads it.
        init: Option<PathBuf>,
    },
    /// inputs: [memory, address]. Combinational read.
    MemRead,
    /// An instance of an extern Verilog module, or of a submodule under `modules()`.
    /// inputs: one per input port. Width 0: it is no value, only `InstanceOut`s are.
    Instance {
        module: String,
        /// Absolute paths of the module's Verilog, read only by simulators.
        /// Empty for a submodule.
        files: Vec<PathBuf>,
        /// Macros simulators define while reading `files`.
        defines: Vec<String>,
        /// Port name of each input.
        ports: Vec<String>,
        /// The first `clocks` inputs are clocks. 0 for a submodule, which is never simulated.
        clocks: usize,
    },
    /// inputs: [instance]. The output port of that name.
    InstanceOut(String),
    Output(String),
    /// A formal property. inputs: `[cond]`, one bit. Width 0: no value, only a check.
    Property {
        kind: PropertyKind,
        name: String,
        clock: NodeId,
        reset: Option<NodeId>,
        /// The module nesting depth at creation, 0 for the top.
        depth: usize,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PropertyKind {
    Assert,
    Assume,
    Cover,
}

/// What a node gives the nodes that read it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Value {
    Signal,
    Memory,
    /// Nothing, so its width is 0.
    None,
}

/// How koel treats a node, apart from the logic it computes.
#[derive(Clone, Debug)]
pub(crate) struct Facts {
    pub value: Value,
    /// Two identical nodes are the same node.
    pub pure: bool,
    /// Kept even when no output depends on it.
    pub root: bool,
    /// Its inputs are sampled on a clock edge, so a loop through it is fine.
    pub registered: bool,
    /// Created without inputs, which must be connected later.
    pub connected_later: bool,
    pub clocks: SmallVec<[NodeId; 1]>,
    pub reset: Option<NodeId>,
    pub enable: Option<NodeId>,
}

pub type Inputs = SmallVec<[NodeId; 3]>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    pub op: Op,
    pub inputs: Inputs,
    pub width: usize,
    pub name: Option<String>,
}

impl Node {
    /// The one place that classifies node kinds. A new [`Op`] must answer here.
    pub(crate) fn facts(&self) -> Facts {
        let logic = Facts {
            value: Value::Signal,
            pure: true,
            root: false,
            registered: false,
            connected_later: false,
            clocks: SmallVec::new(),
            reset: None,
            enable: None,
        };
        match &self.op {
            Op::Const(_)
            | Op::Add
            | Op::Sub
            | Op::And
            | Op::Or
            | Op::Xor
            | Op::Shl(_)
            | Op::Shr(_)
            | Op::Not
            | Op::Eq
            | Op::Lt
            | Op::Mux
            | Op::Concat
            | Op::Select { .. }
            | Op::BitSelect
            | Op::Zext
            | Op::Sext
            | Op::MemRead
            | Op::InstanceOut(_) => logic,
            Op::Input(_) | Op::Inout(_) | Op::Output(_) => Facts {
                pure: false,
                root: true,
                ..logic
            },
            Op::Wire => Facts {
                pure: false,
                connected_later: true,
                ..logic
            },
            Op::Reg {
                clock,
                reset,
                enable,
                ..
            } => Facts {
                pure: false,
                registered: true,
                connected_later: true,
                clocks: smallvec![*clock],
                reset: *reset,
                enable: *enable,
                ..logic
            },
            // A ROM has no clock and never gets inputs.
            Op::Mem { clock, .. } => Facts {
                value: Value::Memory,
                pure: false,
                registered: true,
                connected_later: clock.is_some(),
                clocks: clock.iter().copied().collect(),
                ..logic
            },
            // koel can't see an extern module's side effects, so it stays.
            // shortcut: an extern instance counts as registered, so a combinational path
            // through it goes unchecked; add a per-module `comb` flag if a user needs that check.
            Op::Instance { clocks, .. } => Facts {
                value: Value::None,
                pure: false,
                root: true,
                registered: true,
                clocks: self.inputs.iter().take(*clocks).copied().collect(),
                ..logic
            },
            Op::Property { clock, reset, .. } => Facts {
                value: Value::None,
                pure: false,
                root: true,
                clocks: smallvec![*clock],
                reset: *reset,
                ..logic
            },
        }
    }

    /// Every node this one reads, including its clocks, reset and enable.
    pub fn deps(&self) -> impl Iterator<Item = NodeId> + '_ {
        let f = self.facts();
        let inputs = self.inputs.iter().copied();
        inputs.chain(f.clocks).chain(f.reset).chain(f.enable)
    }

    /// Storage and wires start with no inputs until connected. ROMs never get any.
    pub fn is_pending(&self) -> bool {
        self.inputs.is_empty() && self.facts().connected_later
    }

    pub(crate) fn describe(&self, id: NodeId) -> String {
        match &self.name {
            Some(n) => format!("`{n}`"),
            None => format!("#{} ({:?})", id.0, self.op),
        }
    }
}

pub(crate) fn mask(width: usize) -> u64 {
    if width >= 64 {
        u64::MAX
    } else {
        (1 << width) - 1
    }
}

/// Width rules for one node. Pending nodes skip input checks.
pub(crate) fn check_node(id: NodeId, node: &Node, nodes: &[Node]) -> Result<(), String> {
    let w = node.width;
    if w == 0 && node.facts().value != Value::None {
        return Err(format!("{} has width 0", node.describe(id)));
    }
    let iw: SmallVec<[usize; 3]> = node.inputs.iter().map(|i| nodes[i.0].width).collect();
    let width1 = |n: &Option<NodeId>| n.is_none_or(|n| nodes[n.0].width == 1);
    let ok = match &node.op {
        Op::Input(_) => iw.is_empty(),
        Op::Inout(_) => iw.is_empty() || iw[..] == [1, w],
        Op::Const(v) => iw.is_empty() && v.min_width() <= w,
        Op::Add | Op::Sub | Op::And | Op::Or | Op::Xor => iw[..] == [w, w],
        Op::Shl(_) | Op::Shr(_) | Op::Not => iw[..] == [w],
        Op::Eq | Op::Lt => iw.len() == 2 && iw[0] == iw[1] && w == 1,
        Op::Mux => iw[..] == [1, w, w],
        Op::Concat => !iw.is_empty() && iw.iter().sum::<usize>() == w,
        Op::Select { hi, lo } => iw.len() == 1 && lo <= hi && *hi < iw[0] && w == hi - lo + 1,
        Op::BitSelect => iw.len() == 2 && w == 1,
        Op::Zext | Op::Sext => iw.len() == 1 && iw[0] <= w,
        Op::Reg {
            clock,
            reset,
            enable,
            reset_value,
            ..
        } => {
            (iw.is_empty() || iw[..] == [w])
                && width1(&Some(*clock))
                && width1(reset)
                && width1(enable)
                && reset_value.min_width() <= w
        }
        Op::Mem {
            clock,
            addr_bits,
            init,
        } => {
            (1..=MAX_ADDR_BITS).contains(addr_bits)
                && width1(clock)
                && match clock {
                    Some(_) => init.is_none() && (iw.is_empty() || iw[..] == [1, *addr_bits, w]),
                    None => init.is_some() && iw.is_empty(),
                }
        }
        Op::MemRead => {
            iw.len() == 2
                && iw[0] == w
                && matches!(nodes[node.inputs[0].0].op, Op::Mem { addr_bits, .. } if addr_bits == iw[1])
        }
        Op::Instance { ports, clocks, .. } => {
            w == 0 && iw.len() == ports.len() && iw[..*clocks].iter().all(|&c| c == 1)
        }
        Op::InstanceOut(_) => {
            iw.len() == 1 && matches!(nodes[node.inputs[0].0].op, Op::Instance { .. })
        }
        Op::Wire | Op::Output(_) => iw.is_empty() || iw[..] == [w],
        Op::Property { clock, reset, .. } => {
            w == 0 && iw[..] == [1] && width1(&Some(*clock)) && width1(reset)
        }
    };
    if ok {
        Ok(())
    } else {
        Err(format!(
            "width mismatch in {}: input widths {iw:?}, output width {w}",
            node.describe(id)
        ))
    }
}

/// Untyped signal handle: node index plus the circuit it belongs to.
#[derive(Clone, Copy, Debug)]
pub struct Raw {
    pub(crate) id: NodeId,
    pub(crate) circuit: CircuitId,
}

pub(crate) struct Builder {
    pub(crate) id: CircuitId,
    pub(crate) name: String,
    pub(crate) nodes: Vec<Node>,
    dedup: HashMap<(Op, Inputs, usize), NodeId>,
    /// Every name given to a node so far. A node keeps only one of its names, so its
    /// `name` alone can't tell whether another node asked for the same one.
    named: Vec<(String, NodeId)>,
    /// Module bodies entered below the top one. Properties record it.
    pub(crate) depth: usize,
    /// Set by a module's `circuit()`: the next module body entered is the top.
    pub(crate) top_pending: bool,
    /// Submodules built so far, children first. `None` inlines every module call.
    pub(crate) submodules: Option<Vec<Circuit>>,
}

impl Builder {
    /// Resolve a handle, rejecting handles from another circuit.
    pub(crate) fn own(&self, r: Raw) -> NodeId {
        assert!(
            r.circuit == self.id,
            "koel: signal from a different circuit used while elaborating `{}`",
            self.name
        );
        r.id
    }

    pub(crate) fn raw(&self, id: NodeId) -> Raw {
        Raw {
            id,
            circuit: self.id,
        }
    }

    /// Add a node. Identical pure nodes are hash-consed into one.
    pub(crate) fn push(&mut self, op: Op, ins: &[Raw], width: usize) -> Raw {
        let inputs: Inputs = ins.iter().map(|&r| self.own(r)).collect();
        let id = NodeId(self.nodes.len());
        let node = Node {
            op,
            inputs,
            width,
            name: None,
        };
        if let Err(e) = check_node(id, &node, &self.nodes) {
            panic!("koel: {e}");
        }
        if node.facts().pure {
            let key = (node.op.clone(), node.inputs.clone(), width);
            if let Some(&old) = self.dedup.get(&key) {
                return self.raw(old);
            }
            self.dedup.insert(key, id);
        }
        self.nodes.push(node);
        self.raw(id)
    }

    pub(crate) fn node_mut(&mut self, r: Raw) -> &mut Node {
        let id = self.own(r);
        &mut self.nodes[id.0]
    }

    /// Name a node. An earlier name stays unless `overwrite`.
    pub(crate) fn give_name(&mut self, r: Raw, name: &str, overwrite: bool) {
        let id = self.own(r);
        self.named.push((name.into(), id));
        let old = &mut self.nodes[id.0].name;
        if overwrite || old.is_none() {
            *old = Some(name.into());
        }
    }

    /// The one node that was given `name`.
    pub(crate) fn find(&self, name: &str) -> Raw {
        let mut ids = self.named.iter().filter(|(n, _)| n == name).map(|n| n.1);
        let Some(id) = ids.next() else {
            panic!("koel: no signal named `{name}` so far in `{}`", self.name)
        };
        assert!(
            ids.all(|other| other == id),
            "koel: more than one signal is named `{name}` in `{}`; \
             give the one you want its own name with `.named(\"..\")`",
            self.name
        );
        self.raw(id)
    }
}

/// Held while a `#[koel::module]` body runs, so properties know their nesting depth.
/// The first body under `circuit()` is the top and stays at depth 0.
#[doc(hidden)]
pub struct ModuleScope(bool);

impl ModuleScope {
    pub fn enter() -> ModuleScope {
        with_builder(|b| {
            let nested = !std::mem::take(&mut b.top_pending);
            b.depth += nested as usize;
            ModuleScope(nested)
        })
    }
}

impl Drop for ModuleScope {
    fn drop(&mut self) {
        let nested = self.0 as usize;
        try_with_builder(|b| b.depth -= nested);
    }
}

thread_local! {
    static BUILDERS: RefCell<Vec<Builder>> = const { RefCell::new(Vec::new()) };
}

/// Run `f` on the innermost circuit being elaborated.
pub(crate) fn with_builder<R>(f: impl FnOnce(&mut Builder) -> R) -> R {
    try_with_builder(f).expect(
        "koel: signal used outside module elaboration; build circuits with \
         `Circuit::build` or a `#[koel::module]` function's `circuit()`",
    )
}

pub(crate) fn try_with_builder<R>(f: impl FnOnce(&mut Builder) -> R) -> Option<R> {
    BUILDERS.with_borrow_mut(|stack| stack.last_mut().map(f))
}

/// Push a fresh builder, run `f`, and pop it even if `f` panics.
/// Returns the nodes and any submodules. Properties made by `f` start at `depth`.
pub(crate) fn elaborate(
    name: &str,
    depth: usize,
    submodules: Option<Vec<Circuit>>,
    f: impl FnOnce(),
) -> (Vec<Node>, Vec<Circuit>) {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    struct Pop;
    impl Drop for Pop {
        fn drop(&mut self) {
            BUILDERS.with_borrow_mut(|s| s.pop());
        }
    }
    let id = CircuitId(NEXT.fetch_add(1, Ordering::Relaxed));
    BUILDERS.with_borrow_mut(|s| {
        s.push(Builder {
            id,
            name: name.into(),
            nodes: Vec::new(),
            dedup: HashMap::new(),
            named: Vec::new(),
            depth,
            top_pending: false,
            submodules,
        })
    });
    let _pop = Pop;
    f();
    BUILDERS.with_borrow_mut(|s| {
        let b = s.last_mut().expect("koel: builder stack corrupted");
        (
            std::mem::take(&mut b.nodes),
            b.submodules.take().unwrap_or_default(),
        )
    })
}
