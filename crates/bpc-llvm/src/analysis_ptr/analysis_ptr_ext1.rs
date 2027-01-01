use super::{
    Ctx, MirFunction, MirProgram, MirTerminator, ProgramFacts, PtrState, compute_callees, mark,
    pointer_type, propagate_instr,
};
pub fn infer_pointer_flags(program: &MirProgram, function: &MirFunction) -> Vec<bool> {
    let facts = ProgramFacts::new(program);
    let callee = compute_callees(function);
    let ctx = Ctx {
        facts: &facts,
        function,
        callee: &callee,
    };
    let count = function.vregs.len();
    let mut ptr = vec![false; count];
    for param in &function.params {
        let is_ptr = function
            .vregs
            .get(param.index())
            .is_some_and(|info| pointer_type(&info.ty));
        if is_ptr && let Some(slot) = ptr.get_mut(param.index()) {
            *slot = true;
        }
    }
    if let Some(sret) = function.sret
        && let Some(slot) = ptr.get_mut(sret.index())
    {
        *slot = true;
    }
    for _ in 0..256 {
        let mut changed = false;
        {
            let mut state = PtrState {
                ptr: ptr.as_mut_slice(),
                changed: &mut changed,
            };
            for block in &function.blocks {
                for instr in &block.instrs {
                    propagate_instr(&ctx, instr, &mut state);
                }
                if let Some(MirTerminator::Return(Some(value))) = &block.terminator
                    && pointer_type(&function.return_type)
                {
                    mark(&mut state, *value);
                }
            }
        }
        if !changed {
            break;
        }
    }
    ptr
}
