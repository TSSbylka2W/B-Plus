use crate::ir::{MirConst, MirFunction, MirInstr, MirProgram};
use crate::opt_partial_eval::specialize_program;
use crate::opt_stage5_tests::{function, lower_raw, optimized};

fn pe_functions(program: &MirProgram) -> Vec<&MirFunction> {
    program
        .functions
        .iter()
        .filter(|function| function.name.contains("__pe_"))
        .collect()
}

#[test]
fn specializes_constant_parameter_and_keeps_runtime_parameter() {
    let source = "fn mix(a: i64, b: i64) -> i64 {\n\
        return a * 100 + b\n\
    }\n\
    fn caller(x: i64) {\n\
        print_i64(mix(40, x))\n\
    }\n\
    fn main() {\n\
        caller(5)\n\
    }\n";
    let mut program = lower_raw(source);
    specialize_program(&mut program);
    let clones: Vec<_> = pe_functions(&program)
        .into_iter()
        .filter(|clone| clone.name.starts_with("mix__pe_"))
        .collect();
    assert_eq!(clones.len(), 1);
    let Some(clone) = clones.first() else {
        return;
    };
    assert_eq!(clone.params.len(), 1);
    let entry = &clone.blocks[clone.entry.index()];
    assert!(matches!(
        entry.instrs.first(),
        Some(MirInstr::Const {
            value: MirConst::Int(40),
            ..
        })
    ));
    let caller = function(&program, "caller");
    assert!(caller.blocks.iter().any(|block| {
        block.instrs.iter().any(
            |instr| matches!(instr, MirInstr::FuncAddr { function, .. } if *function == clone.id),
        )
    }));
    assert!(
        caller
            .blocks
            .iter()
            .flat_map(|block| &block.instrs)
            .any(|instr| matches!(instr, MirInstr::Call { args, .. } if args.len() == 1))
    );
    assert!(crate::verify_program(&program, "test.bplus").is_ok());
}

#[test]
fn specializes_all_constant_arguments_to_nullary_clone() {
    let source = "fn square(x: i64) -> i64 {\n\
        return x * x\n\
    }\n\
    fn caller() {\n\
        print_i64(square(9))\n\
    }\n\
    fn main() {\n\
        caller()\n\
    }\n";
    let mut program = lower_raw(source);
    specialize_program(&mut program);
    let clones = pe_functions(&program);
    assert_eq!(clones.len(), 1);
    let Some(clone) = clones.first() else {
        return;
    };
    assert_eq!(clone.params.len(), 0);
    assert_eq!(clone.param_ranges.len(), 0);
    assert_eq!(clone.param_min_lengths.len(), 0);
    let caller = function(&program, "caller");
    assert!(
        caller
            .blocks
            .iter()
            .flat_map(|block| &block.instrs)
            .any(|instr| matches!(instr, MirInstr::Call { args, .. } if args.is_empty()))
    );
    assert!(crate::verify_program(&program, "test.bplus").is_ok());
}

#[test]
fn leaves_non_constant_calls_unchanged() {
    let source = "fn add(a: i64, b: i64) -> i64 {\n\
        return a + b\n\
    }\n\
    fn caller(x: i64, y: i64) {\n\
        print_i64(add(x, y))\n\
    }\n\
    fn main() {\n\
        caller(1 + 0, 2 + 0)\n\
    }\n";
    let mut program = lower_raw(source);
    let before = program.functions.len();
    specialize_program(&mut program);
    assert_eq!(pe_functions(&program).len(), 0);
    assert_eq!(program.functions.len(), before);
    let caller = function(&program, "caller");
    assert!(
        caller
            .blocks
            .iter()
            .flat_map(|block| &block.instrs)
            .any(|instr| matches!(instr, MirInstr::Call { args, .. } if args.len() == 2))
    );
    assert!(crate::verify_program(&program, "test.bplus").is_ok());
}

#[test]
fn reuses_clone_for_same_constant_and_creates_new_for_other() {
    let source = "fn plus(a: i64, b: i64) -> i64 {\n\
        return a + b\n\
    }\n\
    fn caller(x: i64, y: i64) {\n\
        print_i64(plus(1, x))\n\
        print_i64(plus(1, y))\n\
        print_i64(plus(2, x))\n\
    }\n\
    fn main() {\n\
        caller(3, 4)\n\
    }\n";
    let mut program = lower_raw(source);
    specialize_program(&mut program);
    let clones: Vec<_> = pe_functions(&program)
        .into_iter()
        .filter(|clone| clone.name.starts_with("plus__pe_"))
        .collect();
    assert_eq!(clones.len(), 2);
    let caller = function(&program, "caller");
    let mut targets = std::collections::HashSet::new();
    for block in &caller.blocks {
        for instr in &block.instrs {
            if let MirInstr::FuncAddr { function, .. } = instr
                && clones.iter().any(|clone| clone.id == *function)
            {
                targets.insert(*function);
            }
        }
    }
    assert_eq!(targets.len(), 2);
    assert!(crate::verify_program(&program, "test.bplus").is_ok());
}

#[test]
fn optimize_program_specializes_calls_to_recursive_functions() {
    let source = "fn fact(n: i64) -> i64 {\n\
        if n <= 1 {\n\
            return 1\n\
        }\n\
        return n * fact(n - 1)\n\
    }\n\
    fn main() {\n\
        print_i64(fact(5))\n\
    }\n";
    let program = optimized(source);
    assert!(
        program
            .functions
            .iter()
            .any(|function| function.name.starts_with("fact__pe_"))
    );
}
