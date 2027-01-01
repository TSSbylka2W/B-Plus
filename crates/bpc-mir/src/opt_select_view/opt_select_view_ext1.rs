use super::{
    BranchView, HashMap, HashSet, MirConst, MirFunction, MirInstr, MirTerminator, MirVReg,
    speculatable, written_dest,
};
pub fn branch_view(
    function: &MirFunction,
    start: usize,
    static_consts: &HashMap<MirVReg, u64>,
    predicates: &[usize],
    forbidden: &[usize],
) -> Option<BranchView> {
    let mut consts = static_consts.clone();
    let mut written = HashSet::new();
    let mut instrs = Vec::new();
    let mut blocks = Vec::new();
    let mut current = start;
    let target = loop {
        let block = function.blocks.get(current)?;
        let Some(MirTerminator::Goto(next)) = block.terminator.as_ref() else {
            return None;
        };
        for instr in &block.instrs {
            if !speculatable(instr, &consts) {
                return None;
            }
            let dest = written_dest(instr)?;
            consts.remove(&dest);
            if let MirInstr::Const {
                value: MirConst::Int(value),
                ..
            } = instr
            {
                consts.insert(dest, *value);
            }
            written.insert(dest);
            instrs.push(instr.clone());
        }
        blocks.push(current);
        let next_index = next.index();
        let follow = predicates.get(next_index).copied().unwrap_or(0) == 1
            && !forbidden.contains(&next_index)
            && !blocks.contains(&next_index);
        if follow {
            current = next_index;
            continue;
        }
        break *next;
    };
    Some(BranchView {
        instrs,
        target,
        written,
        blocks,
    })
}
