use crate::{MirInstr, MirProgram, optimize_program};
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
    assert_eq!(crate::opt_tiling_tests::loop_nests(&function), 0);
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
    assert_eq!(crate::opt_tiling_tests::loop_nests(&function), 0);
    assert!(const_defs(&function).contains(&84));
}

#[test]
fn keeps_loop_with_symbolic_bound() {
    let source = "fn sum(n: i64) -> i64 {\n\
        var s: i64 = 0\n\
        for i in 0..n { s = s + i * i }\n\
        return s\n\
        }\n\
        fn main() { print_i64(sum(16)) }\n";
    let function = optimized_function(source, "sum");
    assert!(crate::opt_tiling_tests::loop_nests(&function) >= 1);
}

#[test]
fn keeps_loop_above_trip_limit() {
    let source = "fn sum() -> i64 {\n\
        var s: i64 = 0\n\
        for i in 0..2000000000 { s = s + i * i }\n\
        return s\n\
        }\n\
        fn main() { print_i64(sum()) }\n";
    let function = optimized_function(source, "sum");
    assert!(crate::opt_tiling_tests::loop_nests(&function) >= 1);
}

fn store_count(program: &MirProgram, name: &str) -> usize {
    program
        .functions
        .iter()
        .filter(|function| function.name == name)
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
    let before = store_count(&raw, "overwrite");
    let mut program = raw;
    optimize_program(&mut program);
    let after = store_count(&program, "overwrite");
    assert!(after < before, "before={before} after={after}");
}

#[test]
fn reduces_symbolic_linear_recurrence_to_closed_form() {
    let source = "fn sum(n: i64) -> i64 {\n\
        var s: i64 = 0\n\
        for i in 0..n { s = s + i }\n\
        return s\n\
        }\n\
        fn main() { print_i64(sum(16)) }\n";
    let function = optimized_function(source, "sum");
    assert_eq!(crate::opt_tiling_tests::loop_nests(&function), 0);
}

#[test]
fn reduces_symbolic_affine_recurrence_to_closed_form() {
    let source = "fn sum(n: i64) -> i64 {\n\
        var s: i64 = 5\n\
        for i in 3..n { s = s + (2 * i + 7) }\n\
        return s\n\
        }\n\
        fn main() { print_i64(sum(16)) }\n";
    let function = optimized_function(source, "sum");
    assert_eq!(crate::opt_tiling_tests::loop_nests(&function), 0);
}

#[test]
fn keeps_loop_when_accumulator_is_reassigned_first() {
    let source = "fn sum(n: i64) -> i64 {\n\
        var s: i64 = 8\n\
        for i in 0..n {\n\
        s = i + 14\n\
        s = s + 5\n\
        }\n\
        return s\n\
        }\n\
        fn main() { print_i64(sum(16)) }\n";
    let mut program = lower_raw(source);
    let original = program
        .functions
        .iter()
        .find(|function| function.name == "sum")
        .cloned()
        .unwrap_or_else(|| panic!("missing function sum"));
    let before = crate::opt_fuzz_tests::execute(&original, 3);
    optimize_program(&mut program);
    let function = program
        .functions
        .into_iter()
        .find(|function| function.name == "sum")
        .unwrap_or_else(|| panic!("missing function sum"));
    assert_eq!(crate::opt_fuzz_tests::execute(&function, 3), before);
    assert!(crate::opt_tiling_tests::loop_nests(&function) >= 1);
}

#[test]
fn keeps_non_polynomial_recurrence_loop() {
    let source = "fn sum(n: i64) -> i64 {\n\
        var s: i64 = 0\n\
        for i in 0..n { s = s + (i * i) % 97 }\n\
        return s\n\
        }\n\
        fn main() { print_i64(sum(16)) }\n";
    let function = optimized_function(source, "sum");
    assert!(crate::opt_tiling_tests::loop_nests(&function) >= 1);
}

fn assert_closed_form_matches(source: &str, name: &str, inputs: &[u64]) {
    let raw = lower_raw(source);
    let before = raw
        .functions
        .iter()
        .find(|function| function.name == name)
        .unwrap_or_else(|| panic!("missing function {name}"))
        .clone();
    let after = optimized_function(source, name);
    for input in inputs {
        let expected = crate::opt_fuzz_tests::execute(&before, *input);
        let actual = crate::opt_fuzz_tests::execute(&after, *input);
        assert_eq!(actual, expected, "input {input}");
    }
}

#[test]
fn reduces_symbolic_quadratic_sum_to_closed_form() {
    let source = "fn sum(n: i64) -> i64 {\n\
        var s: i64 = 11\n\
        for i in 2..n { s = s + (2 * i * i + 3 * i + 5) }\n\
        return s\n\
        }\n\
        fn main() { print_i64(sum(16)) }\n";
    assert_closed_form_matches(source, "sum", &[0, 1, 2, 3, 4, 7, 16, 97]);
}

#[test]
fn reduces_inclusive_quadratic_sum_to_closed_form() {
    let source = "fn sum(n: i64) -> i64 {\n\
        var s: i64 = 0\n\
        for i in 0..=n { s = s + (i * i - 4 * i + 9) }\n\
        return s\n\
        }\n\
        fn main() { print_i64(sum(16)) }\n";
    assert_closed_form_matches(source, "sum", &[1, 2, 5, 10, 31]);
}

#[test]
fn linear_closed_form_matches_interpreter() {
    let source = "fn sum(n: i64) -> i64 {\n\
        var s: i64 = 5\n\
        for i in 3..n { s = s + (2 * i + 7) }\n\
        return s\n\
        }\n\
        fn main() { print_i64(sum(16)) }\n";
    assert_closed_form_matches(source, "sum", &[0, 2, 3, 4, 16, 80]);
}
