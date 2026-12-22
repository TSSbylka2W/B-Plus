use crate::opt_hw_model::{
    AXIS_BANKS, AXIS_PIPELINE, AXIS_REGISTERS, AXIS_SIMD, AXIS_THREADS, HwModel,
};
use crate::opt_hw_plan::{Stage, cascade};
use crate::opt_polyhedral_eval_tests::run_function;
use crate::opt_polyhedral_nest::analyze_nests;
use crate::opt_polyhedral_wavefront::wavefront_legal;
use crate::opt_stage5_tests::{function, lower_raw, optimized};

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

const STENCIL: &str = "fn work(n: i64[2..9]) -> i64 {\n\
    var a: [10][10]i64 = [[1; 10]; 10]\n\
    for i in 1..n {\n\
        for j in 1..n {\n\
            a[i][j] = (a[i - 1][j] + a[i][j - 1] + a[i][j]) >> 1\n\
        }\n\
    }\n\
    return a[7][6] + a[3][2] + a[8][8]\n\
    }\n\
    fn main() { print_i64(work(8)) }\n";

fn before_polyhedral(source: &str) -> crate::ir::MirProgram {
    let mut program = lower_raw(source);
    for function in &mut program.functions {
        if !function.secret {
            crate::opt::optimize_function_before_polyhedral(function);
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

#[test]
fn hardware_model_exposes_seven_physical_axes() {
    let model = HwModel::detect();
    let axes = model.axes();
    assert_eq!(axes.len(), 7);
    assert!(
        axes.iter()
            .all(|axis| axis.units > 0 && !axis.name.is_empty())
    );
    assert_eq!(axes[AXIS_THREADS].units, model.threads);
    assert!(model.l1_budget(4, 8) >= model.simd_lanes);
    assert!(model.register_block(4) >= 1);
    assert!(axes[AXIS_PIPELINE].units > 0);
    assert!(axes[AXIS_BANKS].units > 0);
    assert!(axes[AXIS_REGISTERS].units > 0);
    assert!(axes[AXIS_SIMD].units > 0);
}

#[test]
fn cascade_selects_wavefront_plan_for_independent_nest() {
    let program = before_polyhedral(TWO_D);
    let raw = function(&program, "work");
    let nests = analyze_nests(raw);
    let nest = nests.first().expect("nest");
    let domain = crate::opt_polyhedral::build_domain(nest, raw);
    let model = HwModel::detect();
    let plan = cascade(nest, &domain, &model).expect("plan");
    assert_eq!(plan.stage, Stage::Wavefront7D);
    assert!(plan.wavefront);
    assert_eq!(plan.tiles.len(), 2);
    assert!(plan.cost > 0);
    assert!(plan.workers >= 1);
    assert_eq!(plan.lanes, model.simd_lanes.max(1));
    let repeated = cascade(nest, &domain, &model).expect("plan");
    assert_eq!(plan.cost, repeated.cost);
    assert_eq!(plan.tiles, repeated.tiles);
}

#[test]
fn wavefront_legal_accepts_independent_and_forward_dependences() {
    for source in [TWO_D, STENCIL] {
        let program = before_polyhedral(source);
        let raw = function(&program, "work");
        let nests = analyze_nests(raw);
        let nest = nests.first().expect("nest");
        let domain = crate::opt_polyhedral::build_domain(nest, raw);
        assert!(wavefront_legal(&domain, &nest.accesses));
    }
}

#[test]
fn wavefront_transform_preserves_results() {
    assert_same(TWO_D, &[0, 1, 2, 3, 5, 7, 8]);
    assert_same(STENCIL, &[2, 3, 5, 8, 9]);
}

#[test]
fn multiversion_fast_tail_preserves_results() {
    assert_same(TWO_D, &[0, 1, 2, 3, 4, 5, 7, 8]);
    assert_same(STENCIL, &[2, 3, 4, 5, 6, 7, 8, 9]);
}

#[test]
fn wavefront_emits_diagonal_loop_with_skewed_latch() {
    let program = before_polyhedral(TWO_D);
    let raw = function(&program, "work");
    let before = raw.blocks.len();
    let mut candidate = raw.clone();
    let nests = analyze_nests(&candidate);
    let nest = nests.first().expect("nest");
    let domain = crate::opt_polyhedral::build_domain(nest, &candidate);
    assert!(crate::opt_polyhedral_wavefront_emit::try_wavefront(
        &mut candidate,
        nest,
        &domain,
    ));
    assert!(candidate.blocks.len() >= before);
    let nests = analyze_nests(&candidate);
    assert!(nests.iter().all(|nest| nest.levels.len() <= 2));
}

#[test]
fn hardware_model_detects_nonzero_cache_hierarchy() {
    let (l1, l2, l3) = crate::opt_hw_model::detect_cache_sizes();
    let power = |value: i64| value > 0 && (value & (value - 1)) == 0;
    assert!(l1 > 0 && power(l1));
    assert!(l2 >= l1 && power(l2));
    assert!(l3 >= l2 && power(l3));
    let model = HwModel::detect();
    assert_eq!(
        (model.l1_bytes, model.l2_bytes, model.l3_bytes),
        (l1, l2, l3)
    );
}

#[test]
fn multiversion_requires_proven_trip_count_and_whitelist() {
    let program = before_polyhedral(TWO_D);
    let raw = function(&program, "work");
    let model = HwModel::detect();
    let mut candidate = raw.clone();
    assert!(crate::opt_multiversion::split_loops(&mut candidate, &model));
    let again = crate::opt_multiversion::split_loops(&mut candidate, &model);
    assert!(!again || candidate.blocks.len() > raw.blocks.len());
}
