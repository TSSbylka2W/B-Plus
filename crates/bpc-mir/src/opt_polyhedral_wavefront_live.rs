use crate::ids::MirVReg;
use crate::ir::MirInstr;
use crate::opt_polyhedral_pure::pure_instruction;
use crate::opt_stream_fusion_ops::collect_uses;
use std::collections::HashSet;

pub fn split_live(
    instrs: &[MirInstr],
    outer_index: MirVReg,
    inner_index: MirVReg,
) -> Option<(Vec<MirInstr>, Vec<MirInstr>)> {
    let mut deps = HashSet::new();
    deps.insert(outer_index);
    deps.insert(inner_index);
    let mut keep = Vec::new();
    let mut moved = Vec::new();
    for instr in instrs {
        let mut uses = HashSet::new();
        collect_uses(instr, &mut uses);
        let dependent = uses.iter().any(|reg| deps.contains(reg));
        if !dependent {
            keep.push(instr.clone());
            continue;
        }
        if !pure_instruction(instr) {
            return None;
        }
        if let Some(dest) = crate::opt::defined_vreg(instr) {
            deps.insert(dest);
        }
        moved.push(instr.clone());
    }
    Some((keep, moved))
}
