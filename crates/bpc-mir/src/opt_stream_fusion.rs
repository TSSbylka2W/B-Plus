use crate::ir::MirFunction;
use crate::opt_stream_fusion_apply::apply_fusion;
use crate::opt_stream_fusion_loops::{analyze_loops, predecessors};
use crate::opt_stream_fusion_ops::ValueFacts;
use crate::opt_stream_fusion_plan::can_fuse;

const MAX_FUSIONS: usize = 16;

pub fn fuse_streams(function: &mut MirFunction) {
    for _ in 0..MAX_FUSIONS {
        if !fuse_once(function) {
            break;
        }
    }
}

fn fuse_once(function: &mut MirFunction) -> bool {
    let facts = ValueFacts::build(function);
    let preds = predecessors(function);
    let loops = analyze_loops(function, &preds, &facts);
    for first in &loops {
        for second in &loops {
            if first.header == second.header {
                continue;
            }
            if second.preheader != first.exit {
                continue;
            }
            if !can_fuse(function, first, second, &facts, &preds) {
                continue;
            }
            apply_fusion(function, first, second);
            return true;
        }
    }
    false
}
