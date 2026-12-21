use crate::ir::{MirFunction, MirInstr, MirProgram};
use crate::opt_polyhedral_cache::{
    AVX2_I64_LANES, L1_BYTES, L2_BYTES, choose_tiles, symbolic_or_large,
};
use crate::opt_polyhedral_dep::{interchange_legal, tiling_legal};
use crate::opt_polyhedral_eval_tests::run_function;
use crate::opt_stage5_tests::{function, lower_raw, optimized};
use bpc_parser::ast::BinaryOp;

const OFFSET_TWO_D: &str = "fn work(n: i64[0..8]) -> i64 {\n\
    var a: [8][8]i64 = [[1; 8]; 8]\n\
    var b: [8][8]i64 = [[0; 8]; 8]\n\
    for i in 1..n {\n\
        for j in 1..n {\n\
            b[i][j] = a[i][j] * 5 + 2\n\
        }\n\
    }\n\
    return b[7][6] + b[1][1] + a[0][0]\n\
    }\n\
    fn main() { print_i64(work(8)) }\n";

const MIXED_SIGN: &str = "fn work(n: i64[0..8]) -> i64 {\n\
    var a: [8][8]i64 = [[1; 8]; 8]\n\
    var b: [8]i64 = [0; 8]\n\
    for i in 1..n {\n\
        for j in 0..n - 1 {\n\
            a[i][j] = a[i - 1][j + 1] + 1\n\
        }\n\
    }\n\
    return a[6][5] + a[1][0] + b[0]\n\
    }\n\
    fn main() { print_i64(work(7)) }\n";

const REPLICATED: &str = "fn work(n: i64[0..8]) -> i64 {\n\
    var a: [8]i64 = [1; 8]\n\
    for i in 1..n {\n\
        for j in 0..n {\n\
            a[i] = a[i - 1] + 1\n\
        }\n\
    }\n\
    return a[7] + a[0]\n\
    }\n\
    fn main() { print_i64(work(8)) }\n";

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

const DIAGONAL: &str = "fn work(n: i64[0..8]) -> i64 {\n\
    var a: [8][8]i64 = [[1; 8]; 8]\n\
    for i in 0..n {\n\
        for j in 0..n - i {\n\
            a[i][j] = a[i][j] + 1\n\
        }\n\
    }\n\
    return a[7][0] + a[0][7] + a[3][2]\n\
    }\n\
    fn main() { print_i64(work(8)) }\n";

const FUTURE_READ: &str = "fn work(n: i64[0..7]) -> i64 {\n\
    var a: [8]i64 = [1; 8]\n\
    var b: [8]i64 = [0; 8]\n\
    for i in 0..n {\n\
        a[i] = a[i] + 3\n\
    }\n\
    for i in 0..n {\n\
        b[i] = a[i + 1] + 2\n\
    }\n\
    return b[0] + b[6] + a[7]\n\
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
    return b[3][3][3]\n\
    }\n\
    fn main() { print_i64(work(4)) }\n";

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

fn assert_same(source: &str, inputs: &[u64]) {
    let raw_program = lower_raw(source);
    let optimized_program = optimized(source);
    let before = function(&raw_program, "work");
    let after = function(&optimized_program, "work");
    for &input in inputs {
        let left = run_function(before, input);
        assert!(left.is_some(), "raw failed for input {input}");
        assert_eq!(left, run_function(after, input), "input {input}");
    }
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

fn assert_tiles_positive_multiple(tiles: &[i64]) {
    for &tile in tiles {
        assert!(tile > 0 && tile <= 64);
        assert_eq!(i128::from(tile) % AVX2_I64_LANES, 0);
    }
}

#[test]
fn tiles_offset_loop_with_nonzero_start_and_preserves_results() {
    let raw_program = lower_raw(OFFSET_TWO_D);
    let optimized_program = optimized(OFFSET_TWO_D);
    let raw = function(&raw_program, "work");
    let after = function(&optimized_program, "work");
    assert!(count_selects(after) > count_selects(raw));
    assert_same(OFFSET_TWO_D, &[0, 1, 2, 3, 5, 7, 8]);
}

#[test]
fn cache_constants_are_documented_and_tiles_align_lanes() {
    assert_eq!(L1_BYTES, 32 * 1024);
    assert_eq!(L2_BYTES, 512 * 1024);
    assert_eq!(AVX2_I64_LANES, 4);
    let program = before_polyhedral(OFFSET_TWO_D);
    let raw = function(&program, "work");
    let nests = crate::opt_polyhedral_nest::analyze_nests(raw);
    assert_eq!(nests.len(), 1);
    if let Some(nest) = nests.first() {
        assert!(symbolic_or_large(nest));
        let tiles = choose_tiles(nest);
        assert!(tiles.is_some());
        if let Some(tiles) = tiles {
            assert_eq!(tiles.len(), 2);
            assert_tiles_positive_multiple(&tiles);
        }
    }
    let three = before_polyhedral(THREE_D);
    let raw_three = function(&three, "work");
    let nests_three = crate::opt_polyhedral_nest::analyze_nests(raw_three);
    if let Some(nest) = nests_three.first() {
        let tiles = choose_tiles(nest);
        assert!(tiles.is_some());
        if let Some(tiles) = tiles {
            assert_eq!(tiles.len(), 3);
            assert_tiles_positive_multiple(&tiles);
        }
    }
}

#[test]
fn tiling_and_interchange_reject_mixed_sign_dependence() {
    let program = before_polyhedral(MIXED_SIGN);
    let raw = function(&program, "work");
    let nests = crate::opt_polyhedral_nest::analyze_nests(raw);
    assert_eq!(nests.len(), 1);
    if let Some(nest) = nests.first() {
        let domain = crate::opt_polyhedral::build_domain(nest, raw);
        assert!(!tiling_legal(&domain, &nest.accesses, 0));
        assert!(!interchange_legal(&domain, &nest.accesses, 0));
        let mut candidate = raw.clone();
        assert!(!crate::opt_polyhedral::try_tile(
            &mut candidate,
            nest,
            &domain
        ));
        assert!(!crate::opt_polyhedral::try_interchange(
            &mut candidate,
            nest,
            &domain
        ));
    }
    let optimized_program = optimized(MIXED_SIGN);
    let after = function(&optimized_program, "work");
    assert_eq!(count_selects(after), 0);
    assert_same(MIXED_SIGN, &[0, 1, 2, 3, 4, 5, 6, 7]);
}

#[test]
fn interchange_rejects_replicated_mixed_dependence() {
    let program = before_polyhedral(REPLICATED);
    let raw = function(&program, "work");
    let nests = crate::opt_polyhedral_nest::analyze_nests(raw);
    assert_eq!(nests.len(), 1);
    if let Some(nest) = nests.first() {
        let domain = crate::opt_polyhedral::build_domain(nest, raw);
        assert!(!tiling_legal(&domain, &nest.accesses, 0));
        assert!(!interchange_legal(&domain, &nest.accesses, 0));
    }
    let optimized_program = optimized(REPLICATED);
    let after = function(&optimized_program, "work");
    assert_eq!(count_selects(after), 0);
    assert_same(REPLICATED, &[0, 1, 2, 3, 4, 5, 6, 7, 8]);
}

#[test]
fn skew_applies_once_and_rejects_diagonal_bounds() {
    let raw_program = lower_raw(TRIANGLE);
    let optimized_program = optimized(TRIANGLE);
    let raw = function(&raw_program, "work");
    let after = function(&optimized_program, "work");
    assert_eq!(
        count_binary(after, BinaryOp::Subtract),
        count_binary(raw, BinaryOp::Subtract) + 1
    );
    assert_same(TRIANGLE, &[0, 1, 2, 3, 4, 5, 6, 7, 8]);
    let diagonal_program = before_polyhedral(DIAGONAL);
    let diagonal = function(&diagonal_program, "work");
    let nests = crate::opt_polyhedral_nest::analyze_nests(diagonal);
    assert_eq!(nests.len(), 1);
    if let Some(nest) = nests.first() {
        let mut candidate = diagonal.clone();
        assert!(!crate::opt_polyhedral_skew::try_skew(&mut candidate, nest));
        let domain = crate::opt_polyhedral::build_domain(nest, diagonal);
        assert!(!crate::opt_polyhedral::try_tile(
            &mut candidate,
            nest,
            &domain
        ));
        assert!(!crate::opt_polyhedral::try_interchange(
            &mut candidate,
            nest,
            &domain
        ));
    }
    let diagonal_optimized = optimized(DIAGONAL);
    let diagonal_after = function(&diagonal_optimized, "work");
    assert_eq!(count_selects(diagonal_after), 0);
    assert_same(DIAGONAL, &[0, 1, 2, 3, 4, 5, 6, 7, 8]);
}

#[test]
fn fusion_rejects_cross_iteration_future_read() {
    let program = before_stream_fusion(FUTURE_READ);
    let raw = function(&program, "work");
    let nests = crate::opt_polyhedral_nest::analyze_nests(raw);
    assert_eq!(nests.len(), 2);
    let mut candidate = raw.clone();
    assert!(!crate::opt_polyhedral_fusion::try_fusion(
        &mut candidate,
        &nests
    ));
    assert_same(FUTURE_READ, &[0, 1, 2, 3, 4, 5, 6, 7]);
}
