use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr};
use crate::opt_cfg::remove_unreachable;
use crate::opt_select_apply::apply_diamond;
use crate::opt_select_view::find_diamond;

pub fn select_diamonds(function: &mut MirFunction) {
    loop {
        remove_unreachable(function);
        let Some(plan) = find_diamond(function) else {
            break;
        };
        apply_diamond(function, plan);
    }
    remove_unreachable(function);
}

pub fn fold_select(
    dest: MirVReg,
    condition: MirVReg,
    then_value: MirVReg,
    else_value: MirVReg,
    consts: &mut std::collections::HashMap<MirVReg, u64>,
) -> MirInstr {
    let condition_bits = consts.get(&condition).copied();
    let chosen = condition_bits.map(|bits| if bits == 0 { else_value } else { then_value });
    if then_value == else_value || condition_bits.is_some() {
        let source = chosen.unwrap_or(then_value);
        let value = consts.get(&source).copied();
        crate::opt::set_const(consts, dest, value);
        return value.map_or(MirInstr::Copy { dest, source }, |bits| {
            crate::opt::const_instr(dest, bits)
        });
    }
    let then_const = consts.get(&then_value).copied();
    let else_const = consts.get(&else_value).copied();
    if let (Some(left), Some(right)) = (then_const, else_const)
        && left == right
    {
        crate::opt::set_const(consts, dest, Some(left));
        return crate::opt::const_instr(dest, left);
    }
    crate::opt::set_const(consts, dest, None);
    MirInstr::Select {
        dest,
        condition,
        then_value,
        else_value,
    }
}
