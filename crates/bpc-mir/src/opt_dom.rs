use crate::ir::{MirFunction, MirTerminator};

const WORD_BITS: usize = 64;

pub struct Dominators {
    words: usize,
    sets: Vec<u64>,
}

impl Dominators {
    pub fn compute(function: &MirFunction) -> Self {
        let blocks = function.blocks.len();
        let words = blocks.div_ceil(WORD_BITS);
        let mut sets = vec![0_u64; blocks.saturating_mul(words)];
        let entry = function.entry.index();
        if blocks == 0 || words == 0 || entry >= blocks {
            return Self { words, sets };
        }
        let successors = successors(function);
        let (order, reachable) = reverse_postorder(&successors, entry, blocks);
        let mut predecessors = vec![Vec::new(); blocks];
        for (source, targets) in successors.iter().enumerate() {
            for &target in targets {
                if target < blocks {
                    predecessors[target].push(source);
                }
            }
        }
        for block in 0..blocks {
            if !reachable[block] {
                continue;
            }
            let row = &mut sets[block * words..(block + 1) * words];
            if block == entry {
                row[entry / WORD_BITS] |= 1_u64 << (entry % WORD_BITS);
            } else {
                row.fill(u64::MAX);
            }
        }
        let mut next = vec![0_u64; words];
        loop {
            let mut changed = false;
            for &block in &order {
                if block == entry {
                    continue;
                }
                next.fill(u64::MAX);
                let mut first = true;
                for &pred in &predecessors[block] {
                    if reachable.get(pred).copied() != Some(true) {
                        continue;
                    }
                    let pred_row = &sets[pred * words..(pred + 1) * words];
                    if first {
                        next.copy_from_slice(pred_row);
                        first = false;
                    } else {
                        for (slot, value) in next.iter_mut().zip(pred_row) {
                            *slot &= *value;
                        }
                    }
                }
                if first {
                    next.fill(0);
                }
                next[block / WORD_BITS] |= 1_u64 << (block % WORD_BITS);
                let row = &mut sets[block * words..(block + 1) * words];
                if row != next.as_slice() {
                    row.copy_from_slice(&next);
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        Self { words, sets }
    }

    pub fn dominates(&self, block: usize, dominated: usize) -> bool {
        if self.words == 0 {
            return false;
        }
        let offset = dominated
            .saturating_mul(self.words)
            .saturating_add(block / WORD_BITS);
        self.sets
            .get(offset)
            .is_some_and(|word| (word >> (block % WORD_BITS)) & 1 != 0)
    }
}

fn reverse_postorder(
    successors: &[Vec<usize>],
    entry: usize,
    blocks: usize,
) -> (Vec<usize>, Vec<bool>) {
    let mut reachable = vec![false; blocks];
    let mut order = Vec::with_capacity(blocks);
    reachable[entry] = true;
    let mut stack = vec![(entry, false)];
    while let Some((block, processed)) = stack.pop() {
        if processed {
            order.push(block);
            continue;
        }
        stack.push((block, true));
        let children = successors.get(block).map_or(&[][..], Vec::as_slice);
        for &child in children.iter().rev() {
            if child < blocks && !reachable[child] {
                reachable[child] = true;
                stack.push((child, false));
            }
        }
    }
    order.reverse();
    (order, reachable)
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
