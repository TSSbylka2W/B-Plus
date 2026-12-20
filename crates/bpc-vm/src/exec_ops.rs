use crate::error::VmError;
use crate::value::{reg, set};
use bpc_mir::MirVReg;

pub fn select_instr(
    regs: &mut [u64],
    dest: MirVReg,
    condition: MirVReg,
    then_value: MirVReg,
    else_value: MirVReg,
) -> Result<(), VmError> {
    let condition = reg(regs, condition)?;
    let chosen = if condition == 0 {
        else_value
    } else {
        then_value
    };
    let value = reg(regs, chosen)?;
    set(regs, dest, value)
}

pub fn bounds_check(regs: &[u64], index: MirVReg, length: MirVReg) -> Result<(), VmError> {
    let value = reg(regs, index)?;
    let bound = reg(regs, length)?;
    if value >= bound {
        return Err(VmError::new("index out of bounds"));
    }
    Ok(())
}
