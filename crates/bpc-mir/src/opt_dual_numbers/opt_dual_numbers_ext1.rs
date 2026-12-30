use super::{MirFunction, Plan, HashSet};
pub fn apply_plan(function: &mut MirFunction, plan: Plan) -> bool {
    let Some(block) = function.blocks.get_mut(plan.block) else {
        return false;
    };
    if plan.add_pos >= block.instrs.len() {
        return false;
    }
    let removed: HashSet<usize> = plan.removed.into_iter().collect();
    if removed.contains(&plan.add_pos) {
        return false;
    }
    let old = std::mem::take(&mut block.instrs);
    let mut kept = Vec::with_capacity(old.len());
    for (index, instr) in old.into_iter().enumerate() {
        if removed.contains(&index) {
            continue;
        }
        kept.push(if index == plan.add_pos {
            plan.replacement.clone()
        } else {
            instr
        });
    }
    block.instrs = kept;
    true
}
