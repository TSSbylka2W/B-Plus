use crate::error::BackendError;
use crate::spirv::emitter::Emitter;
use bpc_mir::{MirFunction, MirTerminator};
use std::collections::{BTreeMap, BTreeSet};

pub struct LoopInfo {
    pub merge: usize,
    pub continue_target: usize,
}

type LoopBuild = (
    Vec<Extra>,
    BTreeMap<usize, LoopInfo>,
    BTreeMap<(usize, usize), usize>,
);

pub enum Extra {
    Branch(usize),
    Return,
}

pub struct Cfg {
    pub original: usize,
    pub order: Vec<usize>,
    pub extras: Vec<Extra>,
    pub labels: Vec<u32>,
    pub loops: BTreeMap<usize, LoopInfo>,
    pub merges: BTreeMap<usize, usize>,
    pub redirect: BTreeMap<(usize, usize), usize>,
}

impl Cfg {
    pub fn build(em: &mut Emitter, function: &MirFunction) -> Result<Self, BackendError> {
        let n = function.blocks.len();
        let entry = function.entry.index();
        if entry >= n {
            return Err(BackendError::new("MIR entry block is out of range"));
        }
        let mut succs = vec![Vec::new(); n];
        for (index, block) in function.blocks.iter().enumerate() {
            let list = match &block.terminator {
                Some(MirTerminator::Goto(target)) => vec![target.index()],
                Some(MirTerminator::Branch {
                    then_block,
                    else_block,
                    ..
                }) => {
                    vec![then_block.index(), else_block.index()]
                }
                _ => Vec::new(),
            };
            for target in &list {
                if *target >= n {
                    return Err(BackendError::new(format!(
                        "MIR branch target block {target} is out of range"
                    )));
                }
            }
            succs[index] = list;
        }
        let order = rpo(entry, &succs);
        let reachable: BTreeSet<usize> = order.iter().copied().collect();
        let mut preds = vec![Vec::new(); n];
        for &node in &order {
            for &succ in &succs[node] {
                if reachable.contains(&succ) {
                    preds[succ].push(node);
                }
            }
        }
        let dom = dominators(entry, &order, &preds, n);
        let pdom = postdominators(&order, &succs, n, &reachable);
        let (mut extras, loops, redirect) =
            build_loops(function, &order, &succs, &reachable, &dom, n, &pdom)?;
        let mut merges = BTreeMap::new();
        for &node in &order {
            if loops.contains_key(&node) {
                continue;
            }
            if let Some(MirTerminator::Branch {
                then_block,
                else_block,
                ..
            }) = &function.blocks[node].terminator
            {
                if then_block.index() == else_block.index() {
                    continue;
                }
                let mut merge = immediate_postdom(node, n, &pdom);
                if merge == n {
                    let index = n + extras.len();
                    extras.push(Extra::Return);
                    merge = index;
                }
                merges.insert(node, merge);
            }
        }
        let total = n + extras.len();
        let mut labels = vec![0u32; total];
        for &node in &order {
            labels[node] = em.id();
        }
        for offset in 0..extras.len() {
            labels[n + offset] = em.id();
        }
        Ok(Self {
            original: n,
            order,
            extras,
            labels,
            loops,
            merges,
            redirect,
        })
    }

    pub fn label(&self, index: usize) -> Result<u32, BackendError> {
        self.labels
            .get(index)
            .copied()
            .ok_or_else(|| BackendError::new(format!("missing block label for index {index}")))
    }
}

fn build_loops(
    function: &MirFunction,
    order: &[usize],
    succs: &[Vec<usize>],
    reachable: &BTreeSet<usize>,
    dom: &[BTreeSet<usize>],
    n: usize,
    pdom: &[BTreeSet<usize>],
) -> Result<LoopBuild, BackendError> {
    let mut latch_map: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for &node in order {
        if function.blocks[node].terminator.is_none() {
            return Err(BackendError::new(format!(
                "MIR block {node} has no terminator"
            )));
        }
        for &succ in &succs[node] {
            if reachable.contains(&succ) && dom[node].contains(&succ) {
                latch_map.entry(succ).or_default().push(node);
            }
        }
    }
    let mut extras: Vec<Extra> = Vec::new();
    let mut loops = BTreeMap::new();
    let mut redirect = BTreeMap::new();
    for (&header, latches) in &latch_map {
        let natural = natural_loop(header, latches, &preds_of(order, succs, reachable));
        let mut merge = immediate_postdom(header, n, pdom);
        while merge != n && natural.contains(&merge) {
            merge = immediate_postdom(merge, n, pdom);
        }
        let merge = if merge == n {
            let index = n + extras.len();
            extras.push(Extra::Return);
            index
        } else {
            merge
        };
        let continue_target = if latches.len() == 1 {
            latches.first().copied().unwrap_or(header)
        } else {
            let index = n + extras.len();
            extras.push(Extra::Branch(header));
            for &latch in latches {
                redirect.insert((latch, header), index);
            }
            index
        };
        loops.insert(
            header,
            LoopInfo {
                merge,
                continue_target,
            },
        );
    }
    Ok((extras, loops, redirect))
}

fn preds_of(order: &[usize], succs: &[Vec<usize>], reachable: &BTreeSet<usize>) -> Vec<Vec<usize>> {
    let mut preds = vec![Vec::new(); succs.len()];
    for &node in order {
        for &succ in &succs[node] {
            if reachable.contains(&succ) {
                preds[succ].push(node);
            }
        }
    }
    preds
}

fn rpo(entry: usize, succs: &[Vec<usize>]) -> Vec<usize> {
    let n = succs.len();
    let mut visited = vec![false; n];
    let mut postorder = Vec::new();
    let mut stack = vec![(entry, 0usize)];
    visited[entry] = true;
    while let Some((node, index)) = stack.pop() {
        if let Some(&next) = succs.get(node).and_then(|list| list.get(index)) {
            stack.push((node, index + 1));
            if !visited[next] {
                visited[next] = true;
                stack.push((next, 0));
            }
        } else {
            postorder.push(node);
        }
    }
    postorder.reverse();
    postorder
}

fn dominators(
    entry: usize,
    order: &[usize],
    preds: &[Vec<usize>],
    n: usize,
) -> Vec<BTreeSet<usize>> {
    let all: BTreeSet<usize> = order.iter().copied().collect();
    let mut dom = vec![BTreeSet::new(); n];
    for &node in order {
        dom[node] = if node == entry {
            BTreeSet::from([entry])
        } else {
            all.clone()
        };
    }
    loop {
        let mut changed = false;
        for &node in order {
            if node == entry {
                continue;
            }
            let mut next = all.clone();
            let mut first = true;
            for &pred in &preds[node] {
                if !all.contains(&pred) {
                    continue;
                }
                if first {
                    next.clone_from(&dom[pred]);
                    first = false;
                } else {
                    next = next.intersection(&dom[pred]).copied().collect();
                }
            }
            if first {
                next.clear();
            }
            next.insert(node);
            if next != dom[node] {
                dom[node] = next;
                changed = true;
            }
        }
        if !changed {
            return dom;
        }
    }
}

fn postdominators(
    order: &[usize],
    succs: &[Vec<usize>],
    n: usize,
    reachable: &BTreeSet<usize>,
) -> Vec<BTreeSet<usize>> {
    let exit = n;
    let mut pdom = vec![BTreeSet::new(); n + 1];
    let all: BTreeSet<usize> = reachable
        .iter()
        .copied()
        .chain(std::iter::once(exit))
        .collect();
    for &node in order {
        pdom[node].clone_from(&all);
    }
    pdom[exit] = BTreeSet::from([exit]);
    loop {
        let mut changed = false;
        for &node in order.iter().rev() {
            let mut next = all.clone();
            let mut first = true;
            for &succ in &succs[node] {
                if !reachable.contains(&succ) {
                    continue;
                }
                if first {
                    next.clone_from(&pdom[succ]);
                    first = false;
                } else {
                    next = next.intersection(&pdom[succ]).copied().collect();
                }
            }
            if first {
                next = BTreeSet::from([exit]);
            }
            next.insert(node);
            if next != pdom[node] {
                pdom[node] = next;
                changed = true;
            }
        }
        if !changed {
            return pdom;
        }
    }
}

fn immediate_postdom(node: usize, _n: usize, pdom: &[BTreeSet<usize>]) -> usize {
    let exit = pdom.len().saturating_sub(1);
    let strict: Vec<usize> = pdom
        .get(node)
        .map_or_default(|set| set.iter().copied().filter(|&item| item != node).collect());
    for &candidate in &strict {
        let dominates_all = strict.iter().all(|&other| {
            other == candidate || pdom.get(other).is_some_and(|set| set.contains(&candidate))
        });
        if dominates_all {
            return candidate;
        }
    }
    exit
}

fn natural_loop(header: usize, latches: &[usize], preds: &[Vec<usize>]) -> BTreeSet<usize> {
    let mut natural = BTreeSet::from([header]);
    let mut stack: Vec<usize> = latches.to_vec();
    while let Some(node) = stack.pop() {
        if !natural.insert(node) {
            continue;
        }
        if let Some(list) = preds.get(node) {
            for &pred in list {
                if pred != header {
                    stack.push(pred);
                }
            }
        }
    }
    natural
}
