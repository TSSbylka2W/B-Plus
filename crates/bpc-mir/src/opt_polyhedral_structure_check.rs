use crate::ir::{MirFunction, MirTerminator};
use crate::opt_polyhedral_structure::Basic;
use std::collections::HashSet;

const MAX_TRAMPOLINES: usize = 8;

pub fn validate_structure(
    function: &MirFunction,
    preds: &[Vec<usize>],
    basics: &[Basic],
    body_block: usize,
) -> Option<()> {
    let last = basics.last()?;
    if preds.get(last.latch).map(Vec::as_slice) != Some(&[body_block][..]) {
        return None;
    }
    let mut used = HashSet::new();
    for basic in basics {
        for block in [basic.header, basic.preheader, basic.latch] {
            if !used.insert(block) {
                return None;
            }
        }
    }
    if !used.insert(body_block) {
        return None;
    }
    for offset in 1..basics.len() {
        let parent = basics.get(offset.checked_sub(1)?)?;
        let child = basics.get(offset)?;
        let mut current = child.else_block;
        let mut link = child.header;
        let mut steps = 0_usize;
        while current != parent.latch {
            let block = function.blocks.get(current)?;
            if !block.instrs.is_empty() {
                return None;
            }
            let MirTerminator::Goto(next) = block.terminator.as_ref()? else {
                return None;
            };
            if !used.insert(current) {
                return None;
            }
            link = current;
            current = next.index();
            steps = steps.saturating_add(1);
            if steps > MAX_TRAMPOLINES {
                return None;
            }
        }
        if preds.get(parent.latch).map(Vec::as_slice) != Some(&[link][..]) {
            return None;
        }
    }
    let outer = basics.first()?;
    if used.contains(&outer.else_block) {
        return None;
    }
    Some(())
}

pub fn collect_trampolines(
    function: &MirFunction,
    basics: &[Basic],
    body_block: usize,
) -> Option<Vec<usize>> {
    let mut trampolines = Vec::new();
    let mut core = HashSet::new();
    for basic in basics {
        core.extend([basic.header, basic.preheader, basic.latch]);
    }
    core.insert(body_block);
    for offset in 1..basics.len() {
        let parent = basics.get(offset.checked_sub(1)?)?;
        let child = basics.get(offset)?;
        let mut current = child.else_block;
        let mut steps = 0_usize;
        while current != parent.latch {
            let block = function.blocks.get(current)?;
            if !block.instrs.is_empty() || core.contains(&current) {
                return None;
            }
            let MirTerminator::Goto(next) = block.terminator.as_ref()? else {
                return None;
            };
            if !trampolines.contains(&current) {
                trampolines.push(current);
            }
            current = next.index();
            steps = steps.saturating_add(1);
            if steps > MAX_TRAMPOLINES {
                return None;
            }
        }
    }
    trampolines.sort_unstable();
    Some(trampolines)
}
