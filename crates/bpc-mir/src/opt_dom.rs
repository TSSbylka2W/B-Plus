use crate::ir::{MirFunction, MirTerminator};

pub struct Dominators {
    sets: Vec<Vec<bool>>,
}

impl Dominators {
    pub fn compute(function: &MirFunction) -> Self {
        let blocks = function.blocks.len();
        let successors = successors(function);
        let mut reachable = vec![false; blocks];
        let entry = function.entry.index();
        if entry < blocks {
            let mut stack = vec![entry];
            while let Some(block) = stack.pop() {
                if reachable.get(block).copied() != Some(false) {
                    continue;
                }
                if let Some(mark) = reachable.get_mut(block) {
                    *mark = true;
                }
                for &target in successors.get(block).map_or(&[][..], Vec::as_slice) {
                    stack.push(target);
                }
            }
        }
        let mut preds = vec![Vec::new(); blocks];
        for (source, targets) in successors.iter().enumerate() {
            for &target in targets {
                if let Some(list) = preds.get_mut(target) {
                    list.push(source);
                }
            }
        }
        let mut sets: Vec<Vec<bool>> = (0..blocks)
            .map(|block| {
                if reachable.get(block).copied() == Some(true) {
                    vec![true; blocks]
                } else {
                    vec![false; blocks]
                }
            })
            .collect();
        if let Some(entry_set) = sets.get_mut(entry) {
            for (index, value) in entry_set.iter_mut().enumerate() {
                *value = index == entry;
            }
        }
        loop {
            let mut changed = false;
            for block in 0..blocks {
                if reachable.get(block).copied() != Some(true) || block == entry {
                    continue;
                }
                let mut next = vec![true; blocks];
                let mut first = true;
                for &pred in preds.get(block).map_or(&[][..], Vec::as_slice) {
                    if reachable.get(pred).copied() != Some(true) {
                        continue;
                    }
                    let Some(pred_set) = sets.get(pred) else {
                        continue;
                    };
                    if first {
                        next.clone_from(pred_set);
                        first = false;
                    } else {
                        for (slot, value) in next.iter_mut().zip(pred_set) {
                            *slot &= *value;
                        }
                    }
                }
                if let Some(slot) = next.get_mut(block) {
                    *slot = true;
                }
                if sets.get(block) != Some(&next) {
                    sets[block] = next;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        Self { sets }
    }

    pub fn dominates(&self, block: usize, dominated: usize) -> bool {
        self.sets
            .get(dominated)
            .and_then(|set| set.get(block))
            .copied()
            .unwrap_or(false)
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
            }) => vec![then_block.index(), else_block.index()],
            _ => Vec::new(),
        })
        .collect()
}
