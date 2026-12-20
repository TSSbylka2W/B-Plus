use crate::{MirInstr, MirProgram, MirTerminator, optimize_program};
use bpc_parser::parse_program;
use bpc_resolver::resolve_program;
use bpc_typecheck::check_program;

fn lower_raw(source: &str) -> MirProgram {
    let parsed = match parse_program(source, "test.bplus") {
        Ok(program) => program,
        Err(error) => panic!("parse failed: {:?}", error.diagnostics()),
    };
    let resolution = match resolve_program(&parsed, "test.bplus") {
        Ok(resolution) => resolution,
        Err(error) => panic!("resolve failed: {:?}", error.diagnostics()),
    };
    let checked = match check_program(&parsed, &resolution, "test.bplus") {
        Ok(checked) => checked,
        Err(error) => panic!("typecheck failed: {:?}", error.diagnostics()),
    };
    let hir = match bpc_hir::lower_program(&parsed, &resolution, &checked, "test.bplus") {
        Ok(hir) => hir,
        Err(error) => panic!("hir failed: {:?}", error.diagnostics()),
    };
    let bir = match bpc_bir::lower_program(&hir, "test.bplus") {
        Ok(bir) => bir,
        Err(error) => panic!("bir failed: {:?}", error.diagnostics()),
    };
    match crate::lower_program(&hir, &bir, "test.bplus") {
        Ok(mir) => mir,
        Err(error) => panic!("mir failed: {:?}", error.diagnostics()),
    }
}

fn optimized_function(source: &str, name: &str) -> crate::MirFunction {
    let mut program = lower_raw(source);
    optimize_program(&mut program);
    program
        .functions
        .into_iter()
        .find(|function| function.name == name)
        .unwrap_or_else(|| panic!("missing function {name}"))
}

fn loop_count(function: &crate::MirFunction) -> usize {
    function
        .blocks
        .iter()
        .enumerate()
        .filter(|(index, block)| {
            matches!(
                block.terminator.as_ref(),
                Some(MirTerminator::Goto(target)) if target.index() <= *index
            )
        })
        .count()
}

fn const_defs(function: &crate::MirFunction) -> Vec<u64> {
    function
        .blocks
        .iter()
        .flat_map(|block| &block.instrs)
        .filter_map(|instr| match instr {
            MirInstr::Const {
                value: crate::MirConst::Int(bits),
                ..
            } => Some(*bits),
            _ => None,
        })
        .collect()
}

#[test]
fn folds_constant_scalar_accumulator_loop() {
    let source = "fn sum() -> i64 {\n\
        var s: i64 = 0\n\
        for i in 0..16 { s = s + i }\n\
        return s\n\
        }\n\
        fn main() { print_i64(sum()) }\n";
    let function = optimized_function(source, "sum");
    assert_eq!(loop_count(&function), 0);
    assert!(const_defs(&function).contains(&120));
}

#[test]
fn folds_constant_table_initialization_loop() {
    let source = "fn make() -> i64 {\n\
        var table: [8]u8 = [0, 0, 0, 0, 0, 0, 0, 0]\n\
        for i in 0..8 { table[i] = (i * 3) as u8 }\n\
        var sum: i64 = 0\n\
        for j in 0..8 { sum = sum + table[j] as i64 }\n\
        return sum\n\
        }\n\
        fn main() { print_i64(make()) }\n";
    let function = optimized_function(source, "make");
    assert_eq!(loop_count(&function), 0);
    assert!(const_defs(&function).contains(&84));
}

#[test]
fn keeps_loop_with_symbolic_bound() {
    let source = "fn sum(n: i64) -> i64 {\n\
        var s: i64 = 0\n\
        for i in 0..n { s = s + i }\n\
        return s\n\
        }\n\
        fn main() { print_i64(sum(16)) }\n";
    let function = optimized_function(source, "sum");
    assert!(loop_count(&function) >= 1);
}

#[test]
fn keeps_loop_above_trip_limit() {
    let source = "fn sum() -> i64 {\n\
        var s: i64 = 0\n\
        for i in 0..1024 { s = s + i }\n\
        return s\n\
        }\n\
        fn main() { print_i64(sum()) }\n";
    let function = optimized_function(source, "sum");
    assert!(loop_count(&function) >= 1);
}

fn store_count(program: &MirProgram) -> usize {
    program
        .functions
        .iter()
        .flat_map(|function| &function.blocks)
        .flat_map(|block| &block.instrs)
        .filter(|instr| matches!(instr, MirInstr::Store { .. } | MirInstr::StoreBe { .. }))
        .count()
}

#[test]
fn removes_overwritten_store_in_block() {
    let source = "fn overwrite() -> i64 {\n\
        var a: [4]i64 = [0, 0, 0, 0]\n\
        a[0] = 1\n\
        a[0] = 2\n\
        a[0] = 3\n\
        return a[0]\n\
        }\n\
        fn main() { print_i64(overwrite()) }\n";
    let raw = lower_raw(source);
    let before = store_count(&raw);
    let mut program = raw;
    optimize_program(&mut program);
    let after = store_count(&program);
    assert!(after < before, "before={before} after={after}");
}
