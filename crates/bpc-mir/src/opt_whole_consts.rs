use crate::ids::MirVReg;
use crate::ir::{MirConst, MirFunction, MirInstr};
use crate::opt::defined_vreg;
use crate::opt_const::{fold_binary, fold_cast, fold_unary};
use bpc_typecheck::Ty;
use std::collections::HashMap;

const MAX_ROUNDS: usize = 16;

pub fn constants(function: &MirFunction) -> HashMap<MirVReg, u64> {
    let mut defs = vec![0_u32; function.vregs.len()];
    for block in &function.blocks {
        for instr in &block.instrs {
            if let Some(dest) = defined_vreg(instr)
                && let Some(slot) = defs.get_mut(dest.index())
            {
                *slot = slot.saturating_add(1);
            }
        }
    }
    let mut values: HashMap<MirVReg, u64> = HashMap::new();
    for _ in 0..MAX_ROUNDS {
        let mut changed = false;
        for block in &function.blocks {
            for instr in &block.instrs {
                let Some(dest) = defined_vreg(instr) else {
                    continue;
                };
                if defs.get(dest.index()).copied() != Some(1) {
                    continue;
                }
                let Some(value) = evaluate(instr, &values, function) else {
                    continue;
                };
                if values.get(&dest).copied() != Some(value) {
                    values.insert(dest, value);
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    values
}

fn evaluate(
    instr: &MirInstr,
    values: &HashMap<MirVReg, u64>,
    function: &MirFunction,
) -> Option<u64> {
    match instr {
        MirInstr::Const {
            value: MirConst::Int(bits),
            ..
        } => Some(*bits),
        MirInstr::Copy { source, .. } => values.get(source).copied(),
        MirInstr::Unary { op, operand, .. } => {
            let bits = values.get(operand).copied()?;
            fold_unary(*op, bits, vreg_ty(function, *operand))
        }
        MirInstr::Binary {
            op, left, right, ..
        } => {
            let lhs = values.get(left).copied()?;
            let rhs = values.get(right).copied()?;
            fold_binary(*op, lhs, rhs, vreg_ty(function, *left))
        }
        MirInstr::Cast {
            operand, target, ..
        } => {
            let bits = values.get(operand).copied()?;
            fold_cast(bits, vreg_ty(function, *operand), target)
        }
        MirInstr::Select {
            condition,
            then_value,
            else_value,
            ..
        } => {
            let flag = values.get(condition).copied()?;
            let chosen = if flag == 0 { else_value } else { then_value };
            values.get(chosen).copied()
        }
        _ => None,
    }
}

fn vreg_ty(function: &MirFunction, reg: MirVReg) -> &Ty {
    function
        .vregs
        .get(reg.index())
        .map_or(&Ty::Any, |info| &info.ty)
}
