use crate::ir::{self, Node, NodeId, Op};
use std::collections::HashSet;

/// An elaborated, checked circuit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Circuit {
    pub name: String,
    /// The full arena, including nodes removed by dead-code elimination.
    pub nodes: Vec<Node>,
    /// Live nodes in topological order; registers and memories count as sources.
    pub order: Vec<NodeId>,
    /// Unique Verilog name per node (empty for dead nodes).
    pub names: Vec<String>,
}

impl Circuit {
    /// Elaborate `f` into a circuit. Signals created inside `f` belong to it.
    /// Panics with a `koel:` message on any elaboration error.
    pub fn build(name: &str, f: impl FnOnce()) -> Circuit {
        let (nodes, _) = ir::elaborate(name, 0, None, f);
        Self::check(name, nodes)
    }

    /// Like `build`, but each module called in `f` becomes its own circuit.
    /// Returns them children first, with `name` last.
    pub(crate) fn build_split(name: &str, depth: usize, f: impl FnOnce()) -> Vec<Circuit> {
        let (nodes, mut modules) = ir::elaborate(name, depth, Some(Vec::new()), f);
        modules.push(Self::check(name, nodes));
        modules
    }

    /// Reject combinational loops and glitching async resets even in dead nodes. A submodule
    /// instance keeps all its logic alive, and hides both from the circuit that holds it.
    pub(crate) fn check_dead_nodes(&self) {
        let order = topo_sort(&self.nodes, &vec![true; self.nodes.len()]);
        check_async_resets(&self.nodes, &order);
    }

    fn check(name: &str, mut nodes: Vec<Node>) -> Circuit {
        check_assigned(&nodes);
        check_widths(&nodes);
        check_property_names(&mut nodes);
        let live = live_nodes(&nodes);
        let order = topo_sort(&nodes, &live);
        check_async_resets(&nodes, &order);
        let names = unique_names(&nodes, &order);
        Circuit {
            name: name.into(),
            nodes,
            order,
            names,
        }
    }

    pub fn node(&self, id: NodeId) -> &Node {
        &self.nodes[id.0]
    }
}

fn check_assigned(nodes: &[Node]) {
    for (i, n) in nodes.iter().enumerate() {
        if n.is_pending() {
            let kind = match n.op {
                Op::Wire => "wire",
                Op::Mem { .. } => "memory",
                _ => "register",
            };
            panic!(
                "koel: {kind} {} declared but never assigned",
                n.describe(NodeId(i))
            );
        }
    }
}

/// Re-check every node: some inputs are connected after creation.
fn check_widths(nodes: &[Node]) {
    for (i, n) in nodes.iter().enumerate() {
        if let Err(e) = ir::check_node(NodeId(i), n, nodes) {
            panic!("koel: {e}");
        }
    }
}

/// Top-level property names must be unique. A module called more than once
/// repeats its own names, so a nested property whose name is taken gets `_1`, `_2`, ...
fn check_property_names(nodes: &mut [Node]) {
    let mut used = HashSet::new();
    for n in nodes.iter() {
        if let Op::Property { name, depth: 0, .. } = &n.op {
            assert!(
                used.insert(name.clone()),
                "koel: duplicate property name `{name}`"
            );
        }
    }
    for n in nodes.iter_mut() {
        let Op::Property { name, depth, .. } = &mut n.op else {
            continue;
        };
        if *depth == 0 {
            continue;
        }
        if used.contains(name.as_str()) {
            *name = (1..)
                .map(|k| format!("{name}_{k}"))
                .find(|c| !used.contains(c))
                .unwrap();
        }
        used.insert(name.clone());
    }
}

/// Dead-code elimination: everything reachable from a root.
fn live_nodes(nodes: &[Node]) -> Vec<bool> {
    let mut live = vec![false; nodes.len()];
    let mut stack: Vec<NodeId> = (0..nodes.len())
        .filter(|&i| nodes[i].facts().root)
        .map(NodeId)
        .collect();
    while let Some(id) = stack.pop() {
        if !std::mem::replace(&mut live[id.0], true) {
            stack.extend(nodes[id.0].deps());
        }
    }
    live
}

/// An async reset acts on any glitch, so only a pin, a register or an extern module
/// may drive it, directly or inverted. Call after `topo_sort`, which rejects wire loops.
fn check_async_resets(nodes: &[Node], order: &[NodeId]) {
    for &id in order {
        let Op::Reg {
            reset: Some(mut source),
            async_reset: true,
            ..
        } = nodes[id.0].op
        else {
            continue;
        };
        while let Op::Wire | Op::Not | Op::Select { .. } = nodes[source.0].op {
            source = nodes[source.0].inputs[0];
        }
        let driver = &nodes[source.0];
        assert!(
            matches!(
                driver.op,
                Op::Input(_) | Op::Inout(_) | Op::Const(_) | Op::Reg { .. } | Op::InstanceOut(_)
            ),
            "koel: the async reset of register {} comes from logic, {}, which can glitch; \
             register it first",
            nodes[id.0].describe(id),
            driver.describe(source)
        );
    }
}

/// Iterative DFS topological sort. Register inputs and memory writes are
/// clocked dependencies, but an async reset reaches the register's output at once.
/// Panics on a combinational loop.
fn topo_sort(nodes: &[Node], live: &[bool]) -> Vec<NodeId> {
    #[derive(Clone, Copy, PartialEq)]
    enum State {
        New,
        Open,
        Done,
    }
    let comb_inputs = |id: NodeId| match &nodes[id.0].op {
        Op::Reg {
            reset,
            async_reset: true,
            ..
        } => reset.as_slice(),
        _ if nodes[id.0].facts().registered => &[],
        _ => &nodes[id.0].inputs[..],
    };
    let mut state = vec![State::New; nodes.len()];
    let mut order = Vec::new();
    for root in (0..nodes.len()).filter(|&i| live[i]).map(NodeId) {
        if state[root.0] != State::New {
            continue;
        }
        state[root.0] = State::Open;
        let mut stack = vec![(root, 0usize)];
        while let Some((id, next)) = stack.last_mut() {
            let id = *id;
            match comb_inputs(id).get(*next) {
                Some(&dep) => {
                    *next += 1;
                    match state[dep.0] {
                        State::New => {
                            state[dep.0] = State::Open;
                            stack.push((dep, 0));
                        }
                        State::Open => {
                            let start = stack.iter().position(|(n, _)| *n == dep).unwrap();
                            let cycle: Vec<String> = stack[start..]
                                .iter()
                                .chain([&(dep, 0)])
                                .map(|(n, _)| nodes[n.0].describe(*n))
                                .collect();
                            panic!("koel: combinational loop: {}", cycle.join(" -> "));
                        }
                        State::Done => {}
                    }
                }
                None => {
                    state[id.0] = State::Done;
                    order.push(id);
                    stack.pop();
                }
            }
        }
    }
    order
}

/// Ports keep their names, user names are kept or suffixed `_1`, `_2`, ...,
/// unnamed nodes get `_t<N>`. Properties get no name, so they never change the HDL.
fn unique_names(nodes: &[Node], order: &[NodeId]) -> Vec<String> {
    let mut names = vec![String::new(); nodes.len()];
    let mut used = HashSet::new();
    for &id in order {
        if let Op::Input(p) | Op::Inout(p) | Op::Output(p) = &nodes[id.0].op {
            assert!(used.insert(p.clone()), "koel: duplicate port name `{p}`");
            names[id.0] = p.clone();
        }
    }
    let mut t = 0;
    for &id in order {
        if !names[id.0].is_empty() || matches!(nodes[id.0].op, Op::Property { .. }) {
            continue;
        }
        let name = match &nodes[id.0].name {
            Some(base) => (0..)
                .map(|k| {
                    if k == 0 {
                        base.clone()
                    } else {
                        format!("{base}_{k}")
                    }
                })
                .find(|c| !used.contains(c))
                .unwrap(),
            None => loop {
                let c = format!("_t{t}");
                t += 1;
                if !used.contains(&c) {
                    break c;
                }
            },
        };
        used.insert(name.clone());
        names[id.0] = name;
    }
    names
}
