use super::{MirFunction, MirVReg, HashMap, MirInstr};
pub fn param_copies(
    target: &MirFunction,
    args: &[MirVReg],
    map: &HashMap<MirVReg, MirVReg>,
) -> Option<Vec<MirInstr>> {
    let mut copies = Vec::with_capacity(target.params.len());
    for (callee_param, arg) in target.params.iter().zip(args) {
        let fresh = map.get(callee_param).copied()?;
        copies.push(MirInstr::Copy {
            dest: fresh,
            source: *arg,
        });
    }
    Some(copies)
}
