use super::{MirFunction, MirSlotId, apply_plan, build_plan, def_counts, hot_blocks};
pub fn narrow_slots(function: &mut MirFunction) -> bool {
    if function.slots.is_empty() {
        return false;
    }
    let defs = def_counts(function);
    let hot = hot_blocks(function);
    let mut plans = Vec::new();
    for slot_index in 0..function.slots.len() {
        let slot = MirSlotId::new(slot_index);
        if let Some(plan) = build_plan(function, slot, &defs, &hot) {
            plans.push(plan);
        }
    }
    if plans.is_empty() {
        return false;
    }
    for plan in &plans {
        apply_plan(function, plan);
    }
    true
}
