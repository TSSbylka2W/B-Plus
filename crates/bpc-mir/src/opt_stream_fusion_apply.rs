use crate::ids::MirBlockId;
use crate::ir::{MirBlock, MirFunction, MirTerminator};
use crate::opt_cfg::remove_unreachable;
use crate::opt_stream_fusion_loops::LoopInfo;
use crate::opt_stream_fusion_ops::rewrite_operands;

pub fn apply_fusion(function: &mut MirFunction, first: &LoopInfo, second: &LoopInfo) {
    let moved_setup = function.blocks[second.preheader].instrs.clone();
    let mut merged_body = function.blocks[second.body].instrs.clone();
    for instr in &mut merged_body {
        rewrite_operands(instr, second.index, first.index);
    }
    let first_preheader = &mut function.blocks[first.preheader];
    first_preheader.instrs.extend(moved_setup);
    let first_body: &mut MirBlock = &mut function.blocks[first.body];
    first_body.instrs.extend(merged_body);
    if let Some(MirTerminator::Branch { else_block, .. }) =
        function.blocks[first.header].terminator.as_mut()
    {
        *else_block = MirBlockId::new(second.exit);
    }
    remove_unreachable(function);
}
