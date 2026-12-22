use crate::ir::MirFunction;
use crate::opt_cfg::remove_unreachable;
use crate::opt_loop::find_loops;
use crate::opt_select_apply::apply_diamond;
use crate::opt_select_view::find_diamond_limited;
use std::collections::HashSet;

const MAX_IF_CONVERT_COST: usize = 16;
const MAX_IF_CONVERT_IMBALANCE: usize = 16;
const MAX_IF_CONVERT_ROUNDS: usize = 64;

pub fn convert_if_statements(function: &mut MirFunction) -> usize {
    let mut converted = 0;
    for _ in 0..MAX_IF_CONVERT_ROUNDS {
        remove_unreachable(function);
        let allowed: HashSet<usize> = find_loops(function)
            .into_iter()
            .flat_map(|item| item.nodes)
            .collect();
        if allowed.is_empty() {
            break;
        }
        let Some(plan) = find_diamond_limited(
            function,
            MAX_IF_CONVERT_COST,
            MAX_IF_CONVERT_IMBALANCE,
            Some(&allowed),
        ) else {
            break;
        };
        apply_diamond(function, plan);
        converted += 1;
    }
    remove_unreachable(function);
    converted
}
