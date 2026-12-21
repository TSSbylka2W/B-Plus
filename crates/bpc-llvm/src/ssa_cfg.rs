use bpc_mir::{MirFunction, MirTerminator};
use std::collections::BTreeSet;

pub fn cfg(function: &MirFunction) -> (Vec<Vec<usize>>, Vec<Vec<bool>>) {
    let blocks = function.blocks.len();
    let mut preds = vec![Vec::new(); blocks];
    for (source, block) in function.blocks.iter().enumerate() {
        let targets: Vec<usize> = match block.terminator.as_ref() {
            Some(MirTerminator::Goto(target)) => vec![target.index()],
            Some(MirTerminator::Branch {
                then_block,
                else_block,
                ..
            }) => vec![then_block.index(), else_block.index()],
            _ => Vec::new(),
        };
        for target in targets {
            if target < blocks && !preds[target].contains(&source) {
                preds[target].push(source);
            }
        }
    }
    for list in &mut preds {
        list.sort_unstable();
    }
    let entry = function.entry.index();
    let mut reachable = vec![false; blocks];
    if entry < blocks {
        let mut stack = vec![entry];
        while let Some(block) = stack.pop() {
            if block >= blocks || reachable[block] {
                continue;
            }
            reachable[block] = true;
            let block = &function.blocks[block];
            match block.terminator.as_ref() {
                Some(MirTerminator::Goto(target)) => stack.push(target.index()),
                Some(MirTerminator::Branch {
                    then_block,
                    else_block,
                    ..
                }) => {
                    stack.push(then_block.index());
                    stack.push(else_block.index());
                }
                _ => {}
            }
        }
    }
    let mut dom: Vec<Vec<bool>> = (0..blocks)
        .map(|block| {
            if reachable[block] {
                vec![true; blocks]
            } else {
                vec![false; blocks]
            }
        })
        .collect();
    if entry < blocks
        && let Some(row) = dom.get_mut(entry)
    {
        row.fill(false);
        row[entry] = true;
    }
    loop {
        let mut changed = false;
        for block in 0..blocks {
            if !reachable[block] || block == entry {
                continue;
            }
            let mut next = vec![true; blocks];
            let mut first = true;
            for &pred in &preds[block] {
                if !reachable[pred] {
                    continue;
                }
                if first {
                    next.clone_from(&dom[pred]);
                    first = false;
                } else {
                    for (slot, value) in next.iter_mut().zip(&dom[pred]) {
                        *slot &= *value;
                    }
                }
            }
            if first {
                next.fill(false);
            }
            next[block] = true;
            if dom[block] != next {
                dom[block] = next;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    (preds, dom)
}

pub fn dom_children(dom: &[Vec<bool>]) -> Vec<Vec<usize>> {
    let blocks = dom.len();
    let mut children = vec![Vec::new(); blocks];
    for block in 0..blocks {
        let mut parent: Option<usize> = None;
        let mut best = usize::MAX;
        for candidate in 0..blocks {
            if candidate == block || !dom[block][candidate] {
                continue;
            }
            let rank = (0..blocks).filter(|row| dom[*row][candidate]).count();
            if rank < best {
                best = rank;
                parent = Some(candidate);
            }
        }
        if let Some(parent) = parent {
            children[parent].push(block);
        }
    }
    children
}

pub fn dominance_frontiers(preds: &[Vec<usize>], dom: &[Vec<bool>]) -> Vec<BTreeSet<usize>> {
    let blocks = dom.len();
    let mut frontiers = vec![BTreeSet::new(); blocks];
    for block in 0..blocks {
        if preds[block].len() < 2 {
            continue;
        }
        for &pred in &preds[block] {
            for source in 0..blocks {
                if dom[pred][source] && !(source != block && dom[block][source]) {
                    frontiers[source].insert(block);
                }
            }
        }
    }
    frontiers
}
