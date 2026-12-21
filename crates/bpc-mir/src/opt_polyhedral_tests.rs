use crate::ir::{MirFunction, MirInstr, MirProgram};
use crate::opt_polyhedral_eval_tests::run_function;
use crate::opt_stage5_tests::{function, lower_raw, optimized};
use bpc_parser::ast::BinaryOp;

const TWO_D: &str = "fn work(n: i64[0..8]) -> i64 {\n\
    var a: [8][8]i64 = [[1; 8]; 8]\n\
    var b: [8][8]i64 = [[0; 8]; 8]\n\
    for i in 0..n {\n\
        for j in 0..n {\n\
            b[i][j] = a[i][j] * 3 + 1\n\
        }\n\
    }\n\
    return b[7][6] + a[0][0]\n\
    }\n\
    fn main() { print_i64(work(7)) }\n";

const THREE_D: &str = "fn work(n: i64[0..4]) -> i64 {\n\
    var a: [4][4][4]i64 = [[[1; 4]; 4]; 4]\n\
    var b: [4][4][4]i64 = [[[0; 4]; 4]; 4]\n\
    for i in 0..n {\n\
        for j in 0..n {\n\
            for k in 0..n {\n\
                b[i][j][k] = a[i][j][k] * 3 + 1\n\
            }\n\
        }\n\
    }\n\
    return b[3][3][3] + a[0][0][0]\n\
    }\n\
    fn main() { print_i64(work(3)) }\n";

const TRIANGLE: &str = "fn work(n: i64[0..8]) -> i64 {\n\
    var a: [8][8]i64 = [[1; 8]; 8]\n\
    for i in 0..n {\n\
        for j in 0..i {\n\
            a[i][j] = a[i][j] + 1\n\
        }\n\
    }\n\
    return a[7][6]\n\
    }\n\
    fn main() { print_i64(work(8)) }\n";

const BRANCHED: &str = "fn work(n: i64[0..8]) -> i64 {\n\
    var a: [8]i64 = [1; 8]\n\
    for i in 0..n {\n\
        for j in 0..n {\n\
            if i > j { a[j] = a[j] + 1 }\n\
        }\n\
    }\n\
    return a[0]\n\
    }\n\
    fn main() { print_i64(work(4)) }\n";

const CALL_BODY: &str = "fn helper(value: i64) -> i64 { return value * 5 }\n\
    fn work(n: i64[0..8]) -> i64 {\n\
    var a: [8]i64 = [1; 8]\n\
    var b: [8]i64 = [0; 8]\n\
    for i in 0..n {\n\
        for j in 0..n {\n\
            b[i] = helper(a[j]) + b[i]\n\
        }\n\
    }\n\
    return b[0]\n\
    }\n\
    fn main() { print_i64(work(4)) }\n";

const NON_AFFINE: &str = "fn work(n: i64[0..8]) -> i64 {\n\
    var a: [8][8]i64 = [[1; 8]; 8]\n\
    var b: [8][8]i64 = [[0; 8]; 8]\n\
    for i in 0..n {\n\
        for j in 0..n {\n\
            b[i][j] = a[(i * j) % 8][j]\n\
        }\n\
    }\n\
    return b[0][0]\n\
    }\n\
    fn main() { print_i64(work(4)) }\n";

const FUSION: &str = "fn work(n: i64[0..8]) -> i64 {\n\
    var a: [8][2]i64 = [[1; 2]; 8]\n\
    var b: [8][2]i64 = [[0; 2]; 8]\n\
    var c: [8][2]i64 = [[0; 2]; 8]\n\
    for i in 0..n {\n\
        b[i][0] = a[i][0] * 3 + 1\n\
    }\n\
    for i in 0..n {\n\
        c[i][0] = b[i][0] + 2\n\
    }\n\
    return c[7][0] + b[0][0]\n\
    }\n\
    fn main() { print_i64(work(8)) }\n";

const DEPTH_FOUR: &str = "fn work(n: i64[0..4]) -> i64 {\n\
    var a: [4][4]i64 = [[1; 4]; 4]\n\
    var b: [4][4]i64 = [[0; 4]; 4]\n\
    for p in 0..n {\n\
        for i in 0..n {\n\
            for j in 0..n {\n\
                for k in 0..n {\n\
                    b[i][j] = a[i][j] + p + k\n\
                }\n\
            }\n\
        }\n\
    }\n\
    return b[3][3] + a[0][0]\n\
    }\n\
    fn main() { print_i64(work(3)) }\n";

fn assert_same(source: &str, name: &str, inputs: &[u64]) {
    let raw_program = lower_raw(source);
    let optimized_program = optimized(source);
    let before = function(&raw_program, name);
    let after = function(&optimized_program, name);
    for &input in inputs {
        let left = run_function(before, input);
        let right = run_function(after, input);
        assert!(left.is_some(), "left run failed for input {input}");
        assert_eq!(left, right, "optimized function differs for input {input}");
    }
}

fn execute(function: &MirFunction, input: u64) -> Option<(u64, u64)> {
    run_function(function, input)
}

fn before_polyhedral(source: &str) -> MirProgram {
    let mut program = lower_raw(source);
    for function in &mut program.functions {
        if !function.secret {
            crate::opt::optimize_function_before_polyhedral(function);
        }
    }
    program
}

fn before_stream_fusion(source: &str) -> MirProgram {
    let mut program = lower_raw(source);
    for function in &mut program.functions {
        if !function.secret {
            crate::opt::optimize_function_before_stream_fusion(function);
        }
    }
    program
}

fn count_selects(function: &MirFunction) -> usize {
    function
        .blocks
        .iter()
        .flat_map(|block| block.instrs.iter())
        .filter(|instr| matches!(instr, MirInstr::Select { .. }))
        .count()
}

fn count_binary(function: &MirFunction, target: BinaryOp) -> usize {
    function
        .blocks
        .iter()
        .flat_map(|block| block.instrs.iter())
        .filter(|instr| matches!(instr, MirInstr::Binary { op, .. } if *op == target))
        .count()
}

fn rejection_keeps_shape(source: &str) -> (usize, usize) {
    let raw_program = lower_raw(source);
    let optimized_program = optimized(source);
    let raw = function(&raw_program, "work");
    let after = function(&optimized_program, "work");
    let selects = count_selects(after);
    (selects, raw.blocks.len().saturating_sub(after.blocks.len()))
}

#[test]
fn tiles_two_dimensional_loop_and_preserves_results() {
    let raw_program = lower_raw(TWO_D);
    let optimized_program = optimized(TWO_D);
    let raw = function(&raw_program, "work");
    let after = function(&optimized_program, "work");
    assert!(count_selects(after) > count_selects(raw));
    assert_same(TWO_D, "work", &[0, 1, 2, 3, 4, 5, 6, 7, 8]);
    assert_eq!(execute(after, 8), Some((5, 0)));
}

#[test]
fn tiles_three_dimensional_loop_and_preserves_results() {
    let raw_program = lower_raw(THREE_D);
    let optimized_program = optimized(THREE_D);
    let raw = function(&raw_program, "work");
    let after = function(&optimized_program, "work");
    assert!(count_selects(after) > count_selects(raw));
    assert_same(THREE_D, "work", &[0, 1, 2, 3, 4]);
    assert_eq!(execute(after, 4), Some((5, 0)));
}

#[test]
fn skews_triangular_loop_and_preserves_results() {
    let raw_program = lower_raw(TRIANGLE);
    let optimized_program = optimized(TRIANGLE);
    let raw = function(&raw_program, "work");
    let after = function(&optimized_program, "work");
    assert!(count_binary(after, BinaryOp::Subtract) > count_binary(raw, BinaryOp::Subtract));
    assert_same(TRIANGLE, "work", &[0, 1, 2, 3, 4, 5, 6, 7, 8]);
    assert_eq!(execute(after, 8), Some((2, 0)));
    assert_eq!(execute(after, 7), Some((1, 0)));
}

#[test]
fn interchange_applies_to_deep_rectangular_nest() {
    let raw_program = before_polyhedral(DEPTH_FOUR);
    let raw = function(&raw_program, "work");
    let nests = crate::opt_polyhedral_nest::analyze_nests(raw);
    assert_eq!(nests.len(), 1);
    let domain = crate::opt_polyhedral::build_domain(&nests[0], raw);
    let mut candidate = raw.clone();
    assert!(crate::opt_polyhedral::try_interchange(
        &mut candidate,
        &nests[0],
        &domain
    ));
    assert!(candidate.blocks.len() > raw.blocks.len());
    crate::opt_cfg::remove_unreachable(&mut candidate);
    assert!(crate::verify::verify_one(&candidate));
    assert!(!crate::opt_polyhedral::optimize_polyhedral(&mut candidate));
    for input in [0, 1, 2, 3, 4] {
        assert_eq!(run_function(raw, input), run_function(&candidate, input));
    }
    let optimized_program = optimized(DEPTH_FOUR);
    assert_same(DEPTH_FOUR, "work", &[0, 1, 2, 3, 4]);
    assert!(optimized_program.functions.len() > 1);
}

#[test]
fn fuses_adjacent_loops_and_preserves_results() {
    let raw_program = before_stream_fusion(FUSION);
    let raw = function(&raw_program, "work");
    let nests = crate::opt_polyhedral_nest::analyze_nests(raw);
    assert_eq!(nests.len(), 2);
    let mut candidate = raw.clone();
    assert!(crate::opt_polyhedral_fusion::try_fusion(
        &mut candidate,
        &nests
    ));
    crate::opt_cfg::remove_unreachable(&mut candidate);
    assert!(candidate.blocks.len() < raw.blocks.len());
    for input in [0, 1, 2, 4, 8] {
        assert_eq!(run_function(raw, input), run_function(&candidate, input));
    }
    assert!(crate::verify::verify_one(&candidate));
    let optimized_program = optimized(FUSION);
    let after = function(&optimized_program, "work");
    for input in [0, 1, 4, 8] {
        assert_eq!(run_function(raw, input), run_function(after, input));
    }
}

#[test]
fn rejects_branched_body_for_tiling() {
    let (selects, _) = rejection_keeps_shape(BRANCHED);
    assert_eq!(selects, 0);
}

#[test]
fn rejects_call_body_for_tiling() {
    let (selects, _) = rejection_keeps_shape(CALL_BODY);
    assert_eq!(selects, 0);
}

#[test]
fn rejects_non_affine_access_for_tiling() {
    let (selects, _) = rejection_keeps_shape(NON_AFFINE);
    assert_eq!(selects, 0);
}
