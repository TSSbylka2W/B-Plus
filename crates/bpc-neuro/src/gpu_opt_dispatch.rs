use bpc_mir::{Loop, MirFunction, TargetDevice};

const STATIC_ITERATIONS: u64 = 64;
const BYTES_PER_INSTR: u64 = 8;

pub fn estimate_loop_work(
    function: &MirFunction,
    item: &Loop,
    hits: Option<&[u64]>,
) -> (u64, u64) {
    let instructions = item
        .nodes
        .iter()
        .filter_map(|index| function.blocks.get(*index))
        .map(|block| u64::try_from(block.instrs.len()).unwrap_or(u64::MAX))
        .fold(0_u64, u64::saturating_add);
    let bytes = instructions.saturating_mul(BYTES_PER_INSTR);
    let observed = hits.map_or(0_u64, |values| {
        item.nodes
            .iter()
            .filter_map(|index| values.get(*index))
            .copied()
            .fold(0_u64, u64::saturating_add)
    });
    let work = if observed > 0 {
        observed
    } else {
        instructions.saturating_mul(STATIC_ITERATIONS)
    };
    (work.max(1), bytes)
}

pub fn select_loop_device(
    function: &MirFunction,
    item: &Loop,
    hits: Option<&[u64]>,
) -> TargetDevice {
    let (work, bytes) = estimate_loop_work(function, item, hits);
    bpc_mir::estimate_route(work, bytes)
}
