use crate::ir::{MirFunction, MirInstr};
use bpc_typecheck::Ty;

pub fn lower_noop_casts(function: &mut MirFunction) {
    let types: Vec<Ty> = function.vregs.iter().map(|info| info.ty.clone()).collect();
    for block in &mut function.blocks {
        for instr in &mut block.instrs {
            let MirInstr::Cast {
                dest,
                operand,
                target,
            } = instr
            else {
                continue;
            };
            let Some(source) = types.get(operand.index()) else {
                continue;
            };
            if noop_cast(source, target) {
                *instr = MirInstr::Copy {
                    dest: *dest,
                    source: *operand,
                };
            }
        }
    }
}

fn noop_cast(source: &Ty, target: &Ty) -> bool {
    if matches!(source, Ty::F32 | Ty::F64) || matches!(target, Ty::F32 | Ty::F64 | Ty::Bool) {
        return false;
    }
    match target {
        Ty::Int(kind) => kind.bits() >= 64,
        _ => true,
    }
}
