use crate::ir::{MirFunction, MirInstr, MirProgram};
use crate::opt_polyhedral_cache::choose_tiles;
use crate::opt_polyhedral_eval_tests::run_function;
use crate::opt_stage5_tests::{function, lower_raw, optimized};

const WIDE_INNER: &str = "fn work(n: i64[0..128]) -> i64 {\n\
    var a: [8][128]i64 = [[1; 128]; 8]\n\
    var b: [8][128]i64 = [[0; 128]; 8]\n\
    for i in 0..8 {\n\
        for j in 0..n {\n\
            b[i][j] = a[i][j] * 3 + 1\n\
        }\n\
    }\n\
    return b[7][100] + b[0][127]\n\
    }\n\
    fn main() { print_i64(work(128)) }\n";

const WIDE_OUTER: &str = "fn work(n: i64[0..32]) -> i64 {\n\
    var a: [32][64]i64 = [[1; 64]; 32]\n\
    var b: [32][64]i64 = [[0; 64]; 32]\n\
    for i in 0..n {\n\
        for j in 0..n {\n\
            b[j][i] = a[j][i] * 5 + 2\n\
        }\n\
    }\n\
    return b[7][20] + b[0][31]\n\
    }\n\
    fn main() { print_i64(work(32)) }\n";

const WIDE_THREE_D: &str = "fn work(n: i64[0..8]) -> i64 {\n\
    var a: [8][8][128]i64 = [[[1; 128]; 8]; 8]\n\
    var b: [8][8][128]i64 = [[[0; 128]; 8]; 8]\n\
    for i in 0..n {\n\
        for j in 0..n {\n\
            for k in 0..n {\n\
                b[i][j][k] = a[i][j][k] * 3 + 1\n\
            }\n\
        }\n\
    }\n\
    return b[7][7][7] + b[3][0][2]\n\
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

fn before_stream_fusion(source: &str) -> MirProgram {
    let mut program = lower_raw(source);
    for function in &mut program.functions {
        if !function.secret {
            crate::opt::optimize_function_before_stream_fusion(function);
        }
    }
    program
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

fn count_selects(function: &MirFunction) -> usize {
    function
        .blocks
        .iter()
        .flat_map(|block| block.instrs.iter())
        .filter(|instr| matches!(instr, MirInstr::Select { .. }))
        .count()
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

fn chosen_tiles(source: &str) -> Vec<i64> {
    let program = before_polyhedral(source);
    let raw = function(&program, "work");
    let nests = crate::opt_polyhedral_nest::analyze_nests(raw);
    let Some(nest) = nests.first() else {
        return Vec::new();
    };
    choose_tiles(nest).unwrap_or_default()
}

const WIDE_FIVE_D: &str = "fn work(n: i64[0..3]) -> i64 {\n\
    var a: [2][2][2][2][2]i64 = [[[[[1; 2]; 2]; 2]; 2]; 2]\n\
    var b: [2][2][2][2][2]i64 = [[[[[0; 2]; 2]; 2]; 2]; 2]\n\
    for i in 0..n {\n\
        for j in 0..n {\n\
            for k in 0..n {\n\
                for l in 0..n {\n\
                    for m in 0..n {\n\
                        b[i][j][k][l][m] = a[i][j][k][l][m] * 3 + 1\n\
                    }\n\
                }\n\
            }\n\
        }\n\
    }\n\
    return b[1][1][1][1][1] + b[0][0][0][0][0]\n\
    }\n\
    fn main() { print_i64(work(2)) }\n";

fn chosen_tiles_for(source: &str) -> Vec<i64> {
    let program = before_polyhedral(source);
    let raw = function(&program, "work");
    let nests = crate::opt_polyhedral_nest::analyze_nests(raw);
    let Some(nest) = nests.first() else {
        return Vec::new();
    };
    let hierarchy =
        crate::opt_polyhedral_nd::hierarchical_tiles(&crate::opt_polyhedral_nd::analyze_axes(nest));
    let tiles = choose_tiles(nest).unwrap_or_default();
    for (level, tile) in tiles.iter().enumerate() {
        let cap = crate::opt_polyhedral_cache::tier_cap(&hierarchy, level);
        assert!(*tile > 0, "tile {tile} is not positive");
        assert!(i128::from(*tile) <= cap, "tile {tile} exceeds cap {cap}");
    }
    tiles
}

#[test]
fn cache_tiles_respect_hierarchy_caps_and_five_dimensions() {
    let inner = chosen_tiles_for(WIDE_INNER);
    assert_eq!(inner.len(), 2);
    let outer = chosen_tiles_for(WIDE_OUTER);
    assert_eq!(outer.len(), 2);
    let three = chosen_tiles_for(WIDE_THREE_D);
    assert_eq!(three.len(), 3);
    let five = chosen_tiles_for(WIDE_FIVE_D);
    assert_eq!(five.len(), 5);
    assert_same(WIDE_FIVE_D, &[0, 1, 2]);
}

#[test]
fn cache_tiles_split_wide_nests_into_multiple_tiles() {
    assert_eq!(chosen_tiles(WIDE_INNER), vec![64, 64]);
    assert_eq!(chosen_tiles(WIDE_OUTER), vec![16, 16]);
    assert_eq!(chosen_tiles(WIDE_THREE_D), vec![4, 64, 64]);
}

#[test]
fn tiles_wide_inner_loop_across_partial_tiles() {
    assert_same(WIDE_INNER, &[0, 1, 63, 64, 65, 70, 127, 128]);
    let raw_program = lower_raw(WIDE_INNER);
    let optimized_program = optimized(WIDE_INNER);
    let raw = function(&raw_program, "work");
    let after = function(&optimized_program, "work");
    assert!(count_selects(after) > count_selects(raw));
}

#[test]
fn tiles_wide_outer_loop_across_partial_tiles() {
    assert_same(WIDE_OUTER, &[0, 1, 15, 16, 17, 20, 31, 32]);
    let raw_program = lower_raw(WIDE_OUTER);
    let optimized_program = optimized(WIDE_OUTER);
    let raw = function(&raw_program, "work");
    let after = function(&optimized_program, "work");
    assert!(count_selects(after) > count_selects(raw));
}

#[test]
fn tiles_wide_three_dimensional_loop_across_tiles() {
    assert_same(WIDE_THREE_D, &[0, 1, 3, 4, 5, 7, 8]);
    let raw_program = lower_raw(WIDE_THREE_D);
    let optimized_program = optimized(WIDE_THREE_D);
    let raw = function(&raw_program, "work");
    let after = function(&optimized_program, "work");
    assert!(count_selects(after) > count_selects(raw));
}

#[test]
fn optimize_polyhedral_fuses_adjacent_loops_directly() {
    let program = before_stream_fusion(FUSION);
    let raw = function(&program, "work");
    let nests = crate::opt_polyhedral_nest::analyze_nests(raw);
    assert_eq!(nests.len(), 2);
    let mut candidate = raw.clone();
    assert!(crate::opt_polyhedral::optimize_polyhedral(&mut candidate));
    assert!(candidate.blocks.len() < raw.blocks.len());
    assert!(crate::verify::verify_one(&candidate));
    for input in [0, 1, 2, 5, 8] {
        assert_eq!(run_function(raw, input), run_function(&candidate, input));
    }
    assert!(!crate::opt_polyhedral::optimize_polyhedral(&mut candidate));
}

#[test]
fn optimized_transforms_are_idempotent_per_pass() {
    for source in [WIDE_OUTER, TRIANGLE] {
        let program = before_polyhedral(source);
        let raw = function(&program, "work");
        let mut candidate = raw.clone();
        assert!(crate::opt_polyhedral::optimize_polyhedral(&mut candidate));
        let after_first = count_selects(&candidate);
        let inserts = candidate
            .blocks
            .iter()
            .flat_map(|block| block.instrs.iter())
            .count();
        assert!(!crate::opt_polyhedral::optimize_polyhedral(&mut candidate));
        let inserts_after = candidate
            .blocks
            .iter()
            .flat_map(|block| block.instrs.iter())
            .count();
        assert_eq!(count_selects(&candidate), after_first);
        assert_eq!(inserts_after, inserts);
    }
}
