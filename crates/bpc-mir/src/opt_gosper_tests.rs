use crate::opt_stage5_tests::{function, lower_raw, optimized};

fn assert_same(source: &str, name: &str, inputs: &[u64]) {
    let raw = lower_raw(source);
    let before = function(&raw, name).clone();
    let after_program = optimized(source);
    let after = function(&after_program, name);
    for input in inputs {
        let expected = crate::opt_fuzz_tests::execute(&before, *input);
        let actual = crate::opt_fuzz_tests::execute(after, *input);
        assert_eq!(actual, expected, "input {input}");
    }
}

fn closed(source: &str, name: &str, inputs: &[u64]) {
    assert_same(source, name, inputs);
    let program = optimized(source);
    let work = function(&program, name);
    assert_eq!(crate::opt_tiling_tests::loop_nests(work), 0);
}

#[test]
fn gosper_collapses_geometric_sum() {
    let source = "fn sum(n: i64) -> i64 {\n\
        var s: i64 = 0\n\
        var t: i64 = 1\n\
        for i in 0..n {\n\
            s = s + t\n\
            t = t * 3\n\
        }\n\
        return s\n\
        }\n\
        fn main() { print_i64(sum(8)) }\n";
    let program = optimized(source);
    let work = function(&program, "sum");
    assert!(work.blocks.iter().any(|block| {
        block
            .instrs
            .iter()
            .any(|instr| matches!(instr, crate::MirInstr::Select { .. }))
    }));
    assert_same(source, "sum", &[0, 1, 2, 3, 5, 10, 20, 21, 32]);
}

#[test]
fn gosper_handles_updated_term_and_fractional_ratio() {
    let source = "fn sum(n: i64) -> i64 {\n\
        var s: i64 = 0\n\
        var t: i64 = 4\n\
        for i in 0..n {\n\
            t = t * -2\n\
            s = s - t\n\
        }\n\
        return s\n\
        }\n\
        fn main() { print_i64(sum(8)) }\n";
    assert_same(source, "sum", &[0, 1, 2, 3, 7, 12, 20]);
}

#[test]
fn gosper_handles_ratio_one_sum() {
    let source = "fn sum(n: i64) -> i64 {\n\
        var s: i64 = 7\n\
        var t: i64 = 5\n\
        for i in 0..n {\n\
            s = s + t\n\
            t = t * 1\n\
        }\n\
        return s\n\
        }\n\
        fn main() { print_i64(sum(8)) }\n";
    assert_same(source, "sum", &[0, 1, 2, 9, 100]);
}

#[test]
fn zeilberger_collapses_affine_recurrence() {
    let source = "fn rec(n: i64) -> i64 {\n\
        var x: i64 = 1\n\
        for i in 0..n {\n\
            x = x * 3 + 2\n\
        }\n\
        return x\n\
        }\n\
        fn main() { print_i64(rec(8)) }\n";
    let program = optimized(source);
    let work = function(&program, "rec");
    assert!(work.blocks.iter().any(|block| {
        block
            .instrs
            .iter()
            .any(|instr| matches!(instr, crate::MirInstr::Select { .. }))
    }));
    assert_same(source, "rec", &[0, 1, 2, 3, 8, 15, 20, 21, 32]);
}

#[test]
fn zeilberger_handles_unit_ratio_and_large_index_guard() {
    let source = "fn rec(n: i64) -> i64 {\n\
        var x: i64 = 9\n\
        for i in 0..n {\n\
            x = x + 4\n\
        }\n\
        return x\n\
        }\n\
        fn main() { print_i64(rec(8)) }\n";
    closed(source, "rec", &[0, 1, 5, 77, 1000]);
}

#[test]
fn zeilberger_handles_zero_ratio() {
    let source = "fn rec(n: i64) -> i64 {\n\
        var x: i64 = 9\n\
        for i in 0..n {\n\
            x = x * 0 + 4\n\
        }\n\
        return x\n\
        }\n\
        fn main() { print_i64(rec(8)) }\n";
    assert_same(source, "rec", &[0, 1, 2, 40, 90]);
}

#[test]
fn gosper_keeps_loop_for_large_ratio_overflow() {
    let source = "fn sum(n: i64) -> i64 {\n\
        var s: i64 = 0\n\
        var t: i64 = 1\n\
        for i in 0..n {\n\
            s = s + t\n\
            t = t * 1000000000\n\
        }\n\
        return s\n\
        }\n\
        fn main() { print_i64(sum(8)) }\n";
    let program = optimized(source);
    let work = function(&program, "sum");
    assert!(crate::opt_tiling_tests::loop_nests(work) >= 1);
}
