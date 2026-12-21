use crate::ir::MirFunction;
use crate::opt_monoid_apply::split_loop;
use crate::opt_monoid_scan::find_monoid_loop;

const MAX_SPLIT_LOOPS: usize = 8;

pub fn split_monoid_loops(function: &mut MirFunction) {
    for _ in 0..MAX_SPLIT_LOOPS {
        let Some(info) = find_monoid_loop(function) else {
            break;
        };
        if !split_loop(function, &info) {
            break;
        }
    }
}
