use crate::ptx::flow::{State, join_into, transfer_block};
use crate::ptx::flow_bounds::loop_plan;
use crate::ptx::flow_edges::edge_state;
use crate::ptx::flow_guard::apply_clamps;
use bpc_mir::{MirFunction, MirTerminator};
use std::collections::{BTreeSet, VecDeque};

pub(crate) struct Cfg {
    pub succs: Vec<Vec<usize>>,
    pub preds: Vec<Vec<usize>>,
    pub components: Vec<Vec<usize>>,
}

impl Cfg {
    pub(crate) fn build(function: &MirFunction) -> Self {
        let count = function.blocks.len();
        let succs = successors(function);
        let preds = predecessors(&succs);
        let reachable = reachable_blocks(function.entry.index(), &succs, count);
        let mut components = tarjan(&succs, &reachable);
        components.reverse();
        Self {
            succs,
            preds,
            components,
        }
    }
}

fn successors(function: &MirFunction) -> Vec<Vec<usize>> {
    function
        .blocks
        .iter()
        .map(|block| match &block.terminator {
            Some(MirTerminator::Goto(target)) => vec![target.index()],
            Some(MirTerminator::Branch {
                then_block,
                else_block,
                ..
            }) => {
                if then_block == else_block {
                    vec![then_block.index()]
                } else {
                    vec![then_block.index(), else_block.index()]
                }
            }
            _ => Vec::new(),
        })
        .collect()
}

fn predecessors(succs: &[Vec<usize>]) -> Vec<Vec<usize>> {
    let mut preds = vec![Vec::new(); succs.len()];
    for (block, targets) in succs.iter().enumerate() {
        for target in targets {
            if let Some(list) = preds.get_mut(*target) {
                list.push(block);
            }
        }
    }
    preds
}

fn reachable_blocks(entry: usize, succs: &[Vec<usize>], count: usize) -> Vec<bool> {
    let mut seen = vec![false; count];
    let mut queue = VecDeque::new();
    if entry < count {
        seen[entry] = true;
        queue.push_back(entry);
    }
    while let Some(block) = queue.pop_front() {
        for target in &succs[block] {
            if let Some(flag) = seen.get_mut(*target)
                && !*flag
            {
                *flag = true;
                queue.push_back(*target);
            }
        }
    }
    seen
}

struct Tarjan<'a> {
    succs: &'a [Vec<usize>],
    reachable: &'a [bool],
    index: Vec<Option<usize>>,
    low: Vec<usize>,
    stack: Vec<usize>,
    on_stack: Vec<bool>,
    next: usize,
    output: Vec<Vec<usize>>,
}

fn tarjan(succs: &[Vec<usize>], reachable: &[bool]) -> Vec<Vec<usize>> {
    let count = succs.len();
    let mut state = Tarjan {
        succs,
        reachable,
        index: vec![None; count],
        low: vec![0; count],
        stack: Vec::new(),
        on_stack: vec![false; count],
        next: 0,
        output: Vec::new(),
    };
    for node in 0..count {
        if reachable[node] && state.index[node].is_none() {
            state.visit(node);
        }
    }
    state.output
}

impl Tarjan<'_> {
    fn visit(&mut self, node: usize) {
        let current = self.next;
        self.next += 1;
        self.index[node] = Some(current);
        self.low[node] = current;
        self.stack.push(node);
        self.on_stack[node] = true;
        let targets = self.succs[node].clone();
        for target in targets {
            if !self.reachable[target] {
                continue;
            }
            if self.index[target].is_none() {
                self.visit(target);
                self.low[node] = self.low[node].min(self.low[target]);
            } else if self.on_stack[target] {
                let target_index = self.index[target].unwrap_or(usize::MAX);
                self.low[node] = self.low[node].min(target_index);
            }
        }
        if self.low[node] == current {
            let mut component = Vec::new();
            while let Some(member) = self.stack.pop() {
                self.on_stack[member] = false;
                component.push(member);
                if member == node {
                    break;
                }
            }
            self.output.push(component);
        }
    }
}

pub(crate) fn process_loop(
    function: &MirFunction,
    cfg: &Cfg,
    component: &[usize],
    initial: &State,
    in_final: &mut [Option<State>],
    out_states: &mut [Option<State>],
) -> Result<(), crate::error::BackendError> {
    let members: BTreeSet<usize> = component.iter().copied().collect();
    let mut entry_state: Option<State> = None;
    for block in component {
        if *block == function.entry.index() {
            join_into(&mut entry_state, initial);
        }
        for pred in &cfg.preds[*block] {
            if members.contains(pred) {
                continue;
            }
            if let Some(out) = out_states[*pred].as_ref() {
                let edge = edge_state(function, *pred, out, *block);
                join_into(&mut entry_state, &edge);
            }
        }
    }
    let entry_state = entry_state.unwrap_or_else(|| vec![None; function.vregs.len()]);
    let (clamps, _bound) = loop_plan(function, component, &entry_state).map_err(|message| {
        crate::error::BackendError::new(format!("kernel `{}`: {message}", function.name))
    })?;
    let mut states: Vec<Option<State>> = vec![None; function.blocks.len()];
    for block in component {
        let mut seed: Option<State> = None;
        if *block == function.entry.index() {
            join_into(&mut seed, initial);
        }
        for pred in &cfg.preds[*block] {
            if members.contains(pred) {
                continue;
            }
            if let Some(out) = out_states[*pred].as_ref() {
                let edge = edge_state(function, *pred, out, *block);
                join_into(&mut seed, &edge);
            }
        }
        if let Some(mut state) = seed {
            apply_clamps(&mut state, &clamps);
            states[*block] = Some(state);
        }
    }
    let mut queue: VecDeque<usize> = component
        .iter()
        .copied()
        .filter(|block| states[*block].is_some())
        .collect();
    let mut iterations = 0_usize;
    while let Some(block) = queue.pop_front() {
        iterations += 1;
        if iterations > 50_000 {
            return Err(crate::error::BackendError::new(format!(
                "static bounds analysis did not converge in kernel `{}`",
                function.name
            )));
        }
        let Some(state) = states[block].clone() else {
            continue;
        };
        in_final[block] = Some(state.clone());
        let out = transfer_block(function, &function.blocks[block], state);
        out_states[block] = Some(out.clone());
        for target in &cfg.succs[block] {
            if !members.contains(target) {
                continue;
            }
            let mut edge = edge_state(function, block, &out, *target);
            apply_clamps(&mut edge, &clamps);
            if let Some(slot) = states.get_mut(*target)
                && join_into(slot, &edge)
            {
                queue.push_back(*target);
            }
        }
    }
    Ok(())
}

