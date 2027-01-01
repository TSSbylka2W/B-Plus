use super::{
    HashMap, HashSet, HeaderPlan, HeaderScan, LoopShape, MemoryEffects, MirFunction, MirInstr, Ty,
    fresh_vreg, instr_dest,
};
pub fn validate_effects(scan: &HeaderScan, effects: &MemoryEffects) -> Result<(), &'static str> {
    let conflict = effects
        .slot_writes
        .iter()
        .any(|slot| scan.header_read.contains(slot) || scan.header_written.contains(slot));
    if conflict {
        return Err("bound_varying");
    }
    if effects.pointer_write && scan.external_pointer_read {
        return Err("bound_varying");
    }
    Ok(())
}

pub fn allocate_plan(
    function: &mut MirFunction,
    shape: &LoopShape,
    header_instrs: &[MirInstr],
    header_defined: HashSet<crate::ids::MirVReg>,
) -> Result<HeaderPlan, &'static str> {
    let mut map = HashMap::new();
    for (position, instr) in header_instrs.iter().enumerate() {
        if position == shape.compare_pos {
            continue;
        }
        if let Some(dest) = instr_dest(instr) {
            let ty = function
                .vregs
                .get(dest.index())
                .map_or(Ty::Any, |info| info.ty.clone());
            let fresh = fresh_vreg(function, ty);
            map.insert(dest, fresh);
        }
    }
    let mapped_bound = if header_defined.contains(&shape.bound) {
        *map.get(&shape.bound).ok_or("header_unsupported")?
    } else {
        shape.bound
    };
    Ok(HeaderPlan {
        map,
        defined: header_defined,
        mapped_bound,
    })
}
