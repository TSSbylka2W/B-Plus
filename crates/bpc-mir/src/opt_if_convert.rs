use crate::ir::MirFunction;
use crate::opt_cfg::remove_unreachable;
use crate::opt_loop::find_loops;
use crate::opt_select_apply::apply_diamond;
use crate::opt_select_view::find_diamond_limited;
use crate::opt_telemetry::{record_applied, record_run, record_skip};
use std::collections::HashSet;

const MAX_IF_CONVERT_COST: usize = 16;
const MAX_IF_CONVERT_IMBALANCE: usize = 16;
const MAX_IF_CONVERT_ROUNDS: usize = 64;

pub fn convert_if_statements(function: &mut MirFunction) -> usize {
    record_run("if_convert");
    let mut converted = 0;
    let mut saw_loop = false;
    for _ in 0..MAX_IF_CONVERT_ROUNDS {
        remove_unreachable(function);
        let allowed: HashSet<usize> = find_loops(function)
            .into_iter()
            .flat_map(|item| item.nodes)
            .collect();
        if allowed.is_empty() {
            break;
        }
        saw_loop = true;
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
    if converted > 0 {
        record_applied("if_convert", converted as u64);
    } else {
        record_skip(
            "if_convert",
            if saw_loop { "no_diamond" } else { "no_loops" },
        );
    }
    converted
}
