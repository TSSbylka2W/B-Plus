use crate::ids::MirBlockId;
use crate::ir::{MirFunction, MirTerminator};

pub fn simplify_gotos(function: &mut MirFunction) {
    let count = function.blocks.len();
    if count == 0 {
        return;
    }
    let targets: Vec<MirBlockId> = (0..count)
        .map(|index| resolve(MirBlockId::new(index), function))
        .collect();
    for block in &mut function.blocks {
        if block.instrs.is_empty() && matches!(block.terminator, Some(MirTerminator::Goto(_))) {
            continue;
        }
        let map = |id: MirBlockId| targets.get(id.index()).copied().unwrap_or(id);
        let replacement = match block.terminator.as_ref() {
            Some(MirTerminator::Branch {
                then_block,
                else_block,
                ..
            }) if then_block == else_block => Some(MirTerminator::Goto(*then_block)),
            _ => None,
        };
        if let Some(terminator) = replacement {
            block.terminator = Some(terminator);
        } else if let Some(MirTerminator::Goto(target)) = block.terminator.as_mut() {
            *target = map(*target);
        }
    }
    let entry = function.entry.index();
    if let Some(target) = targets.get(entry).copied() {
        function.entry = target;
    }
    crate::opt_cfg::remove_unreachable(function);
}

fn resolve(start: MirBlockId, function: &MirFunction) -> MirBlockId {
    let mut current = start;
    for _ in 0..function.blocks.len() {
        let Some(block) = function.blocks.get(current.index()) else {
            break;
        };
        if !block.instrs.is_empty() {
            break;
        }
        match block.terminator {
            Some(MirTerminator::Goto(next)) if next != current => current = next,
            _ => break,
        }
    }
    current
}
