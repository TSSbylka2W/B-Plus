use super::{MirVReg, BlockDefs, HashMap, BinaryOp};
pub fn masked_source(
    reg: MirVReg,
    limit: usize,
    defs: &BlockDefs,
    counts: &HashMap<MirVReg, usize>,
) -> Option<()> {
    if counts.get(&reg).copied() != Some(1) {
        return None;
    }
    let binary = *defs.binaries.get(&reg)?;
    if binary.op != BinaryOp::BitAnd || binary.pos >= limit {
        return None;
    }
    let mask = [
        defs.consts.get(&binary.left),
        defs.consts.get(&binary.right),
    ]
    .into_iter()
    .flatten()
    .find(|entry| entry.pos < binary.pos)?
    .value;
    (0..=15).contains(&mask).then_some(())
}
