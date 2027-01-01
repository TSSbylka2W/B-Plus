use crate::ir::MirFunction;
use crate::opt_monoid_apply::split_loop;
use crate::opt_monoid_scan::find_monoid_loop_pure;

const MAX_UNROLL_LOOPS: usize = 8;

pub fn unroll_reductions(function: &mut MirFunction) -> usize {
    let mut unrolled = 0usize;
    for _ in 0..MAX_UNROLL_LOOPS {
        let Some(info) = find_monoid_loop_pure(function) else {
            break;
        };
        if !split_loop(function, &info) {
            break;
        }
        unrolled += 1;
    }
    unrolled
}
