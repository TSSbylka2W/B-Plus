use crate::ir::MirFunction;
use crate::opt_fuzz_tests::execute;
use crate::opt_stage5_tests::{function, lower_raw};
use crate::opt_synth_bridge::optimize_synth_bridge;

const SYNTH_SOURCE: &str = r"fn work(x: i64) -> i64 {
    let a: i64 = x + 1
    let b: i64 = a + 2
    let c: i64 = b * 8
    let z: i64 = x - x
    return c + z
}

fn main() {
    print_i64(work(5))
}
";

const FOLD_SOURCE: &str = r"fn work(x: i64) -> i64 {
    let a: i64 = x & 0
    let b: i64 = x - x
    return a + b + 15
}

fn main() {
    print_i64(work(5))
}
";

fn prepared(source: &str, name: &str) -> MirFunction {
    let raw = lower_raw(source);
    let mut function = function(&raw, name).clone();
    crate::opt_copy::propagate_copies(&mut function);
    crate::opt_assign::coalesce_into_def(&mut function);
    crate::opt_copy::coalesce_single_def_copies(&mut function);
    crate::opt_cast::lower_noop_casts(&mut function);
    crate::opt_copy::propagate_copies(&mut function);
    crate::opt_copy::coalesce_single_def_copies(&mut function);
    crate::opt_cfg::eliminate_dead_code(&mut function);
    function
}

fn count_instrs(function: &MirFunction) -> usize {
    function.blocks.iter().map(|block| block.instrs.len()).sum()
}

#[test]
fn synth_bridge_optimizes_slice_and_preserves_results() {
    let before = prepared(SYNTH_SOURCE, "work");
    let mut after = before.clone();
    let changed = optimize_synth_bridge(&mut after);
    assert!(changed);
    assert!(crate::verify::verify_one(&after));
    assert!(count_instrs(&after) < count_instrs(&before));
    for input in [0_u64, 1, 5, 9] {
        let expected = execute(&before, input);
        let actual = execute(&after, input);
        assert_eq!(actual, expected, "input {input}");
    }
}

#[test]
fn synth_bridge_folds_identities_to_constant() {
    let before = prepared(FOLD_SOURCE, "work");
    let mut after = before.clone();
    assert!(optimize_synth_bridge(&mut after));
    assert!(crate::verify::verify_one(&after));
    assert!(count_instrs(&after) < count_instrs(&before));
    for input in [0_u64, 2, 7] {
        let expected = execute(&before, input);
        let actual = execute(&after, input);
        assert_eq!(actual, expected, "input {input}");
        assert_eq!(actual.map(|pair| pair.0), Some(15));
    }
}

#[test]
fn synth_bridge_keeps_unprofitable_slice() {
    let before = prepared(
        "fn work(x: i64, y: i64) -> i64 { return x + y }\nfn main() { print_i64(work(1, 2)) }\n",
        "work",
    );
    let mut after = before.clone();
    assert!(!optimize_synth_bridge(&mut after));
    assert_eq!(after, before);
}
