use super::{MirFunction, MirInstr, MirVReg, fresh};
pub fn select_into(
    function: &mut MirFunction,
    out: &mut Vec<MirInstr>,
    condition: MirVReg,
    then_value: MirVReg,
    else_value: MirVReg,
) -> MirVReg {
    let dest = fresh(function);
    out.push(MirInstr::Select {
        dest,
        condition,
        then_value,
        else_value,
    });
    dest
}
