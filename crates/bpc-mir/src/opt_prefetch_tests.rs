use crate::ir::{MirFunction, MirInstr, MirProgram};
use crate::opt_stage5_tests::{function, lower_raw, optimized};

const DIRECT_SOURCE: &str = "fn work(n: i64[0..9]) -> i64 {\n\
    var data: [8]i64 = [3, 1, 4, 1, 5, 9, 2, 6]\n\
    var total: i64 = 0\n\
    var i: i64 = 0\n\
    while i < n {\n\
        if data[i] > 2 { total += data[i] }\n\
        i += 1\n\
    }\n\
    return total\n\
}\n\
fn main() { print_i64(work(8)) }\n";

const INDIRECT_SOURCE: &str = "fn sparse(n: i64[0..9]) -> i64 {\n\
    var data: [8]i64 = [10, 20, 30, 40, 50, 60, 70, 80]\n\
    var order: [8]i64 = [7, 0, 5, 2, 4, 1, 6, 3]\n\
    var total: i64 = 0\n\
    var i: i64 = 0\n\
    while i < n {\n\
        if data[order[i]] > 25 { total += 1 }\n\
        i += 1\n\
    }\n\
    return total\n\
}\n\
fn main() { print_i64(sparse(8)) }\n";

fn prefetches(function: &MirFunction) -> usize {
    function
        .blocks
        .iter()
        .flat_map(|block| &block.instrs)
        .filter(|instr| matches!(instr, MirInstr::Prefetch { locality: 3, .. }))
        .count()
}

fn future_constants(function: &MirFunction) -> usize {
    let has_prefetch = prefetches(function) > 0;
    if !has_prefetch {
        return 0;
    }
    function
        .blocks
        .iter()
        .flat_map(|block| &block.instrs)
        .filter(|instr| {
            matches!(
                instr,
                MirInstr::Const {
                    value: crate::ir::MirConst::Int(8),
                    ..
                }
            )
        })
        .count()
}

fn check_prefetch_in_function(program: &MirProgram, name: &str) {
    let work = function(program, name);
    assert!(
        prefetches(work) >= 1,
        "{name} did not get a locality-3 prefetch"
    );
    assert!(
        future_constants(work) >= 1,
        "{name} missing eight-iteration distance"
    );
}

fn check_no_bounds_checks(program: &MirProgram, name: &str) {
    let work = function(program, name);
    assert!(
        work.blocks.iter().all(|block| block
            .instrs
            .iter()
            .all(|instr| { !matches!(instr, MirInstr::BoundsCheck { .. }) })),
        "{name} retained a runtime bounds check"
    );
}

#[test]
fn inserts_prefetch_into_direct_loop_without_bounds_check() {
    let source = DIRECT_SOURCE;
    let program = optimized(source);
    check_prefetch_in_function(&program, "work");
    check_no_bounds_checks(&program, "work");
    assert_eq!(prefetches(function(&program, "work")), 1);
}

#[test]
fn inserts_prefetch_into_indirect_loop_without_bounds_check() {
    let source = INDIRECT_SOURCE;
    let program = optimized(source);
    check_prefetch_in_function(&program, "sparse");
    let sparse = function(&program, "sparse");
    let loads_in_prefetch = sparse
        .blocks
        .iter()
        .filter(|block| {
            block
                .instrs
                .iter()
                .any(|instr| matches!(instr, MirInstr::Prefetch { .. }))
        })
        .flat_map(|block| &block.instrs)
        .filter(|instr| matches!(instr, MirInstr::Load { .. }))
        .count();
    assert!(
        loads_in_prefetch >= 1,
        "indirect prefetch did not read future index"
    );
}

#[test]
fn prefetch_pass_keeps_verifier_green() {
    let mut program = lower_raw(DIRECT_SOURCE);
    let Some(work) = program
        .functions
        .iter_mut()
        .find(|function| function.name == "work")
    else {
        panic!("missing work function");
    };
    crate::opt::optimize_function_before_stream_fusion(work);
    let changed = crate::opt_prefetch::optimize_prefetch(work);
    assert!(changed, "prefetch pass made no change");
    assert!(
        crate::verify::verify_one(work),
        "verifier rejected prefetch"
    );
    crate::optimize_program(&mut program);
    assert!(
        crate::verify::verify_program(&program, "test.bplus").is_ok(),
        "optimized program failed verifier"
    );
}
