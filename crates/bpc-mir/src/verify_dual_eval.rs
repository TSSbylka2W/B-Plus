use crate::ir::{MirConst, MirFunction, MirInstr, MirTerminator};
use crate::opt_ctfe_exec::{State, canonical, execute_strict};
use bpc_typecheck::Ty;

const MAX_STEPS: usize = 2_000_000;

fn step_value(instr: &MirInstr, state: &mut State, types: &[Ty]) -> bool {
    if matches!(
        instr,
        MirInstr::FuncAddr { .. } | MirInstr::ReadEvent { .. } | MirInstr::Opaque { .. }
    ) {
        return false;
    }
    if matches!(instr, MirInstr::MulHigh { .. }) {
        if let MirInstr::MulHigh { dest, left, right } = instr
            && let (Some(first), Some(second)) = (
                state.values.get(left).copied(),
                state.values.get(right).copied(),
            )
        {
            let high = u128::from(first).wrapping_mul(u128::from(second)) >> 64;
            state.values.insert(*dest, u64::try_from(high).unwrap_or(0));
            return true;
        }
        return false;
    }
    execute_strict(instr, state, types).is_ok()
}

fn step(instr: &MirInstr, state: &mut State, types: &[Ty], function: &MirFunction) -> bool {
    if let MirInstr::Const {
        dest,
        value: MirConst::Int(bits),
    } = instr
    {
        let kind = match function.vregs.get(dest.index()).map(|info| &info.ty) {
            Some(Ty::Int(kind)) => Some(*kind),
            _ => None,
        };
        let value = kind.map_or(*bits, |kind| crate::opt_const::truncate(*bits, kind));
        state.values.insert(*dest, value);
        return true;
    }
    step_value(instr, state, types)
}

fn is_supported_const(instr: &MirInstr) -> bool {
    match instr {
        MirInstr::Const { value, .. } => matches!(value, MirConst::Int(_)),
        _ => true,
    }
}

pub fn evaluate_function(function: &MirFunction, input: u64) -> Option<u64> {
    if function.params.len() > 1 {
        return None;
    }
    let types: Vec<Ty> = function.vregs.iter().map(|info| info.ty.clone()).collect();
    let mut state = State::default();
    if let Some(param) = function.params.first() {
        state.values.insert(*param, input);
    }
    let mut block = function.entry.index();
    for _ in 0..MAX_STEPS {
        let current = function.blocks.get(block)?;
        for instr in &current.instrs {
            if !is_supported_const(instr) || !step(instr, &mut state, &types, function) {
                return None;
            }
        }
        match current.terminator.as_ref()? {
            MirTerminator::Goto(target) => block = target.index(),
            MirTerminator::Branch {
                condition,
                then_block,
                else_block,
            } => {
                let flag = state.values.get(condition).copied()?;
                block = if flag != 0 {
                    then_block.index()
                } else {
                    else_block.index()
                };
            }
            MirTerminator::Return(Some(value)) => {
                let result = state.values.get(value).copied()?;
                return Some(canonical(result, Some(&function.return_type)));
            }
            MirTerminator::Return(None) => return Some(0),
            MirTerminator::Unreachable => return None,
        }
    }
    None
}

pub fn dual_evaluate(function: &MirFunction, input: u64) -> Option<(u64, u64)> {
    let value = evaluate_function(function, input)?;
    let stepped = input.wrapping_add(1);
    let next = evaluate_function(function, stepped)?;
    Some((value, next))
}
