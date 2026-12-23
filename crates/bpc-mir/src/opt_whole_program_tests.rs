use crate::ids::MirBlockId;
use crate::ir::{MirConst, MirInstr, MirProgram, MirTerminator};
use crate::opt_fuzz_tests::execute;
use crate::opt_stage5_tests::{function, lower_raw, optimized};
use crate::opt_string_cfg::{instr_uses, term_uses};
use crate::opt_whole_program::specialize_constants;
use crate::verify_program;
use bpc_hir::FunctionId;
use std::collections::HashSet;

const BIG_SOURCE: &str = "fn large(x: i64) -> i64 {\n\
    var v: i64 = 0\n\
    if x == 0 { v += 1 }\n\
    if x == 1 { v += 1 }\n\
    if x == 2 { v += 1 }\n\
    if x == 3 { v += 1 }\n\
    if x == 4 { v += 1 }\n\
    if x == 5 { v += 1 }\n\
    if x == 6 { v += 1 }\n\
    if x == 7 { v += 1 }\n\
    if x == 8 { v += 1 }\n\
    if x == 9 { v += 1 }\n\
    if x == 10 { v += 1 }\n\
    if x == 11 { v += 1 }\n\
    if x == 12 { v += 1 }\n\
    if x == 13 { v += 1 }\n\
    if x == 14 { v += 1 }\n\
    if x == 15 { v += 1 }\n\
    if x == 16 { v += 1 }\n\
    return v\n\
}\n\
fn calc(a: i64) -> i64 { return large(7) + a }\n\
fn main() { print_i64(calc(read_i64())) }\n";

const NEGATIVE_SOURCE: &str = "fn magnitude(x: i64) -> i64 {\n\
    if x < 0 { return 0 - x }\n\
    return x\n\
}\n\
fn work() -> i64 { return magnitude(-5) }\n\
fn main() { print_i64(work()) }\n";

const PASSED_SOURCE: &str = "fn target(x: i64) -> i64 {\n\
    if x > 0 { return x + 1 }\n\
    return x - 1\n\
}\n\
fn apply(f: fn(i64) -> i64, x: i64) -> i64 { return f(x) }\n\
fn work(x: i64) -> i64 { return apply(target, x) }\n\
fn main() { print_i64(work(read_i64())) }\n";

fn function_ids(program: &MirProgram) -> HashSet<FunctionId> {
    program
        .functions
        .iter()
        .map(|function| function.id)
        .collect()
}

#[test]
fn specialization_clones_large_callee_and_substitutes_constants() {
    let mut program = lower_raw(BIG_SOURCE);
    let before_ids = function_ids(&program);
    let rewritten = specialize_constants(&mut program);
    assert_eq!(rewritten, 1);
    let variants: Vec<_> = program
        .functions
        .iter()
        .filter(|function| function.name.starts_with("large__spec_"))
        .collect();
    assert_eq!(variants.len(), 1);
    let variant = variants[0];
    assert!(!before_ids.contains(&variant.id));
    assert!(verify_program(&program, "test.bplus").is_ok());
    let entry = &variant.blocks[variant.entry.index()];
    assert!(matches!(
        entry.instrs.first(),
        Some(MirInstr::Const {
            value: MirConst::Int(7),
            ..
        })
    ));
    let mut used = HashSet::new();
    for block in &variant.blocks {
        for instr in &block.instrs {
            used.extend(instr_uses(instr));
        }
        used.extend(term_uses(block.terminator.as_ref()));
    }
    assert!(variant.params.iter().all(|param| !used.contains(param)));
}

#[test]
fn specialization_preserves_calc_results() {
    let program = optimized(BIG_SOURCE);
    let calc = function(&program, "calc");
    assert!(calc.blocks.iter().all(|block| {
        block
            .instrs
            .iter()
            .all(|instr| !matches!(instr, MirInstr::Call { .. }))
    }));
    for input in [0_u64, 1, 5, 9, 42] {
        let expected = 1_i64.wrapping_add(input.cast_signed());
        let actual = execute(calc, input).map(|pair| pair.0);
        assert_eq!(actual, Some(expected.cast_unsigned()), "input {input}");
    }
}

#[test]
fn specialization_handles_negative_constants() {
    let mut program = lower_raw(NEGATIVE_SOURCE);
    let rewritten = specialize_constants(&mut program);
    assert_eq!(rewritten, 1);
    assert!(verify_program(&program, "test.bplus").is_ok());
    let variant = program
        .functions
        .iter()
        .find(|function| function.name.starts_with("magnitude__spec_"));
    let Some(variant) = variant else {
        panic!("specialized magnitude variant");
    };
    for input in [0_u64, 1, 7] {
        assert_eq!(execute(variant, input).map(|pair| pair.0), Some(5));
    }
    let optimized = optimized(NEGATIVE_SOURCE);
    let work = function(&optimized, "work");
    assert!(work.blocks.iter().all(|block| {
        block
            .instrs
            .iter()
            .all(|instr| !matches!(instr, MirInstr::Call { .. }))
    }));
    assert!(work.blocks.iter().any(|block| {
        block.instrs.iter().any(|instr| {
            matches!(
                instr,
                MirInstr::Const {
                    value: MirConst::Int(5),
                    ..
                }
            )
        })
    }));
}

#[test]
fn specialization_skips_address_taken_functions() {
    let mut program = lower_raw(PASSED_SOURCE);
    let rewritten = specialize_constants(&mut program);
    assert_eq!(rewritten, 0);
    assert!(
        program
            .functions
            .iter()
            .all(|function| !function.name.starts_with("target__spec_"))
    );
    assert!(verify_program(&program, "test.bplus").is_ok());
}

const ENTRY_SOURCE: &str = "fn pick(x: i64) -> i64 {\n\
    if x > 0 { return x + 1 }\n\
    return x - 1\n\
}\n\
fn calc(x: i64) -> i64 { return pick(x) }\n\
fn main() { print_i64(calc(read_i64())) }\n";

fn remap_block(id: MirBlockId, shift: usize, count: usize) -> MirBlockId {
    MirBlockId::new(id.index().saturating_add(shift) % count)
}

fn remap_entry_terminator(terminator: MirTerminator, shift: usize, count: usize) -> MirTerminator {
    match terminator {
        MirTerminator::Goto(target) => MirTerminator::Goto(remap_block(target, shift, count)),
        MirTerminator::Branch {
            condition,
            then_block,
            else_block,
        } => MirTerminator::Branch {
            condition,
            then_block: remap_block(then_block, shift, count),
            else_block: remap_block(else_block, shift, count),
        },
        other => other,
    }
}

#[test]
fn inline_follows_nonzero_entry_block() {
    let mut program = lower_raw(ENTRY_SOURCE);
    let pick = function_mut(&mut program, "pick");
    let count = pick.blocks.len();
    assert!(count > 1);
    let shift = 1;
    pick.blocks.rotate_left(shift);
    for block in &mut pick.blocks {
        block.terminator = block
            .terminator
            .take()
            .map(|term| remap_entry_terminator(term, shift, count));
    }
    pick.entry = remap_block(pick.entry, shift, count);
    assert_ne!(pick.entry.index(), 0);
    crate::opt_inline::inline_program(&mut program);
    assert!(verify_program(&program, "test.bplus").is_ok());
    let calc = function_mut(&mut program, "calc");
    crate::opt_cfg::eliminate_dead_code(calc);
    assert!(calc.blocks.iter().all(|block| {
        block
            .instrs
            .iter()
            .all(|instr| !matches!(instr, MirInstr::Call { .. }))
    }));
    for (input, expected) in [(5_u64, 6_u64), (9, 10)] {
        assert_eq!(
            execute(calc, input).map(|pair| pair.0),
            Some(expected),
            "input {input}"
        );
    }
}

fn function_mut<'a>(program: &'a mut MirProgram, name: &str) -> &'a mut crate::ir::MirFunction {
    program
        .functions
        .iter_mut()
        .find(|function| function.name == name)
        .expect("function")
}

#[test]
fn specialization_skips_secret_functions() {
    let source = "fn helper(x: i64) -> i64 { if x > 0 { return 1 } return 2 }\n\
        fn work() -> i64 { return helper(4) }\n\
        fn main() { print_i64(work()) }\n";
    let mut program = lower_raw(source);
    for function in &mut program.functions {
        if function.name == "helper" {
            function.secret = true;
        }
    }
    assert_eq!(specialize_constants(&mut program), 0);
}
