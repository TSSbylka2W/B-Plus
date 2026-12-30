use crate::error::BackendError;
use crate::spirv::cfg_dom::{
    dominators, immediate_postdom, natural_loop, postdominators, preds_of, rpo,
};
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
