use crate::ir::{MirFunction, MirInstr, MirTerminator};
use crate::opt_stage5_tests::{function, lower_raw, optimized};

fn select_count(function: &MirFunction) -> usize {
    function
        .blocks
        .iter()
        .flat_map(|block| &block.instrs)
        .filter(|instr| matches!(instr, MirInstr::Select { .. }))
        .count()
}

fn branch_count(function: &MirFunction) -> usize {
    function
        .blocks
        .iter()
        .filter(|block| matches!(block.terminator, Some(MirTerminator::Branch { .. })))
        .count()
}

const HEAVY_LOOP: &str = "fn heavy_loop(x: i64) -> i64 {\n\
    var a: i64 = x\n\
    for i in 0..8 {\n\
        if a > 0 {\n\
            a = a + 1\n\
            a = a * 2\n\
            a = a + 3\n\
            a = a - 4\n\
            a = a * 5\n\
            a = a + 6\n\
            a = a - 7\n\
        } else {\n\
            a = a + 5\n\
        }\n\
    }\n\
    return a\n\
    }\n\
    fn main() { print_i64(heavy_loop(3)) }\n";

#[test]
fn converts_long_pure_loop_diamond_into_select() {
    let before = function(&lower_raw(HEAVY_LOOP), "heavy_loop").clone();
    let program = optimized(HEAVY_LOOP);
    let after = function(&program, "heavy_loop");
    assert_eq!(select_count(after), 1);
    assert_eq!(branch_count(after), 1);
    for input in 0..6_u64 {
        let expected = crate::opt_fuzz_tests::execute(&before, input);
        let actual = crate::opt_fuzz_tests::execute(after, input);
        assert_eq!(actual, expected, "input {input}");
    }
}

#[test]
fn keeps_loop_diamond_with_runtime_division() {
    let source = "fn guarded_loop(x: i64) -> i64 {\n\
        var a: i64 = x\n\
        for i in 0..4 {\n\
            if a != 0 { a = 100 / a } else { a = 2 }\n\
        }\n\
        return a\n\
        }\n\
        fn main() { print_i64(guarded_loop(4)) }\n";
    let program = optimized(source);
    let guarded = function(&program, "guarded_loop");
    assert_eq!(select_count(guarded), 0);
    assert!(branch_count(guarded) >= 2);
}

#[test]
fn converts_boolean_mask_update_in_loop() {
    let source = "fn mask_loop(x: i64, seed: i64) -> i64 {\n\
        var a: i64 = seed\n\
        for i in 0..10 {\n\
            let flag: bool = ((x >> i) & 1) != 0\n\
            if flag { a = a ^ (x + i) } else { a = a + (x - i) }\n\
        }\n\
        return a\n\
        }\n\
        fn main() { print_i64(mask_loop(7, 3)) }\n";
    let program = optimized(source);
    let mask_loop = function(&program, "mask_loop");
    assert_eq!(select_count(mask_loop), 1);
    assert_eq!(branch_count(mask_loop), 1);
}

#[test]
fn if_convert_records_applied_and_skip_telemetry() {
    let mut raw = lower_raw(HEAVY_LOOP);
    let heavy = raw
        .functions
        .iter_mut()
        .find(|item| item.name == "heavy_loop")
        .expect("heavy_loop function");
    crate::opt_telemetry::reset_opt_report();
    assert!(crate::opt_if_convert::convert_if_statements(heavy) >= 1);
    let report = crate::opt_telemetry::take_opt_report();
    let stats = report.passes.get("if_convert").cloned().unwrap_or_default();
    assert_eq!(stats.runs, 1);
    assert!(stats.applied >= 1);
    let plain = "fn work(x: i64) -> i64 { return x + 1 }\nfn main() { print_i64(work(2)) }\n";
    let raw = lower_raw(plain);
    let work = function(&raw, "work");
    let mut work = work.clone();
    crate::opt_telemetry::reset_opt_report();
    assert_eq!(crate::opt_if_convert::convert_if_statements(&mut work), 0);
    let report = crate::opt_telemetry::take_opt_report();
    let stats = report.passes.get("if_convert").cloned().unwrap_or_default();
    assert_eq!(stats.skipped, 1);
    assert_eq!(stats.skip_reasons.get("no_loops"), Some(&1));
}
