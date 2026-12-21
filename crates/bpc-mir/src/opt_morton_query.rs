use crate::ir::{MirBlock, MirFunction};
use crate::opt_morton_plan::{Edit, Pending, QueryEntry};
use crate::opt_range::{Range, get, transfer_instr};

fn evaluate_order(
    slice: &[usize],
    queries: &[QueryEntry],
    block: &MirBlock,
    initial: Option<Vec<Range>>,
    results: &mut [Option<bool>],
) {
    let Some(mut state) = initial else {
        return;
    };
    let mut cursor = 0_usize;
    for (pos, instr) in block.instrs.iter().enumerate() {
        while cursor < slice.len() {
            let Some(order_index) = slice.get(cursor).copied() else {
                break;
            };
            let Some(query) = queries.get(order_index) else {
                break;
            };
            if query.pos != pos {
                break;
            }
            let range = get(&state, query.index);
            if let Some(slot) = results.get_mut(order_index) {
                *slot = Some(range.lo >= 0 && range.hi < query.limit);
            }
            cursor += 1;
        }
        transfer_instr(instr, &mut state);
    }
}

fn commit_results(
    queries: &[QueryEntry],
    results: &[Option<bool>],
    slot_ok: &mut [bool],
    pending: &mut [Vec<Pending>],
) {
    for (index, query) in queries.iter().enumerate() {
        let passed = results.get(index).copied().flatten() == Some(true);
        if !passed {
            if let Some(flag) = slot_ok.get_mut(query.slot) {
                *flag = false;
            }
            continue;
        }
        if let Some(list) = pending.get_mut(query.slot) {
            list.push(Pending {
                block: query.block,
                pos: query.pos,
                edit: Edit::Index {
                    index: query.index,
                    bits: query.bits,
                    dims: query.dims,
                },
            });
        }
    }
}

pub fn resolve_queries(
    function: &MirFunction,
    queries: &[QueryEntry],
    slot_ok: &mut [bool],
    pending: &mut [Vec<Pending>],
) {
    if queries.is_empty() {
        return;
    }
    let states = crate::opt_bce::range_states(function);
    let mut order: Vec<usize> = (0..queries.len()).collect();
    order.sort_by_key(|index| {
        queries
            .get(*index)
            .map_or((usize::MAX, usize::MAX), |query| (query.block, query.pos))
    });
    let mut results: Vec<Option<bool>> = vec![None; queries.len()];
    let mut cursor = 0_usize;
    while cursor < order.len() {
        let Some(first) = order.get(cursor).and_then(|index| queries.get(*index)) else {
            break;
        };
        let block_index = first.block;
        let mut end = cursor;
        while end < order.len()
            && order
                .get(end)
                .and_then(|index| queries.get(*index))
                .is_some_and(|query| query.block == block_index)
        {
            end += 1;
        }
        if let Some(block) = function.blocks.get(block_index) {
            let initial = states.get(block_index).cloned().flatten();
            let Some(slice) = order.get(cursor..end) else {
                break;
            };
            evaluate_order(slice, queries, block, initial, &mut results);
        }
        cursor = end;
    }
    commit_results(queries, &results, slot_ok, pending);
}
