use crate::{MirInstr, MirProgram, MirTerminator, optimize_program, verify_program};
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

fn optimized(source: &str) -> MirProgram {
    let mut program = lower_raw(source);
    optimize_program(&mut program);
    if let Err(error) = verify_program(&program, "test.bplus") {
        panic!("verify failed: {:?}", error.diagnostics());
    }
    program
}

fn main_function(program: &MirProgram) -> &crate::MirFunction {
    let Some(function) = program
        .functions
        .iter()
        .find(|function| function.name == "main")
    else {
        panic!("main function");
    };
    function
}

fn has_binary(function: &crate::MirFunction, op: bpc_parser::ast::BinaryOp) -> bool {
    function.blocks.iter().any(|block| {
        block.instrs.iter().any(|instr| {
            matches!(
                instr,
                MirInstr::Binary {
                    op: candidate,
                    ..
                } if *candidate == op
            )
        })
    })
}

#[test]
fn folds_constants_and_algebraic_identities() {
    let program = optimized(
        "fn main() { let x: i64 = 2 + 3 * 4; print_i64(x + 0); print_i64((x * 1) - 0); }",
    );
    let main = main_function(&program);
    assert!(!has_binary(main, bpc_parser::ast::BinaryOp::Add));
    assert!(!has_binary(main, bpc_parser::ast::BinaryOp::Multiply));
    assert!(!has_binary(main, bpc_parser::ast::BinaryOp::Subtract));
    let constants = main
        .blocks
        .iter()
        .flat_map(|block| &block.instrs)
        .filter(|instr| {
            matches!(
                instr,
                MirInstr::Const {
                    value: crate::MirConst::Int(14),
                    ..
                }
            )
        });
    assert!(constants.count() >= 1);
}

#[test]
fn folds_constant_branch_and_drops_unreachable_blocks() {
    let raw = lower_raw("fn main() { if 1 + 1 == 2 { print_i64(1) } else { print_i64(2) } }");
    let before = main_function(&raw).blocks.len();
    let program = optimized("fn main() { if 1 + 1 == 2 { print_i64(1) } else { print_i64(2) } }");
    let main = main_function(&program);
    let branches = main
        .blocks
        .iter()
        .filter(|block| matches!(block.terminator, Some(MirTerminator::Branch { .. })))
        .count();
    assert_eq!(branches, 0);
    assert!(main.blocks.len() < before);
}

#[test]
fn removes_dead_pure_instructions() {
    let program = optimized(
        "fn main() { let unused: i64 = 40 + 2; var x: i64 = 5; x = x + 1; print_i64(x); }",
    );
    let main = main_function(&program);
    assert!(!has_binary(main, bpc_parser::ast::BinaryOp::Add));
}

#[test]
fn simplifies_xor_cancellation_or_self_and_zero_mask() {
    let program = optimized(
        "fn main() { let x: i64 = read_i64() print_i64((x ^ 7) ^ 7) print_i64(x | x) print_i64(x & 0) }",
    );
    let main = main_function(&program);
    assert!(!has_binary(main, bpc_parser::ast::BinaryOp::BitXor));
    assert!(!has_binary(main, bpc_parser::ast::BinaryOp::BitOr));
    assert!(!has_binary(main, bpc_parser::ast::BinaryOp::BitAnd));
    let mismatch = optimized("fn main() { let x: i64 = read_i64() print_i64((x ^ 7) ^ 8) }");
    assert!(has_binary(
        main_function(&mismatch),
        bpc_parser::ast::BinaryOp::BitXor
    ));
}

#[test]
fn folds_same_operand_comparisons_and_subtractions() {
    let program = optimized(
        "fn main() { let x: i64 = read_i64() print_bool(x == x) print_i64((x - x) as i64) }",
    );
    let main = main_function(&program);
    assert!(!has_binary(main, bpc_parser::ast::BinaryOp::Equal));
    assert!(!has_binary(main, bpc_parser::ast::BinaryOp::Subtract));
}

#[test]
fn removes_dead_scan_eq_instructions() {
    let program = optimized(
        "fn main() { var bytes: [16]u8 = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0] \
         let mask: u32 = bytes.scan_eq(1 as u8) print_i64(42) }",
    );
    let main = main_function(&program);
    let has_scan = main.blocks.iter().any(|block| {
        block
            .instrs
            .iter()
            .any(|instr| matches!(instr, MirInstr::ScanEq { .. }))
    });
    assert!(!has_scan);
}

#[test]
fn folds_shift_roundtrip_only_with_proven_interval() {
    let program = optimized(
        "#[total] fn narrow(x: i64[0..7]) -> i64 { return (x << 60) >> 60 }\n\
         #[total] fn wide(x: i64[0..100]) -> i64 { return (x << 60) >> 60 }\n\
         fn main() { print_i64(narrow(3)); print_i64(wide(5)) }",
    );
    let narrow = program
        .functions
        .iter()
        .find(|function| function.name == "narrow");
    assert!(
        narrow
            .is_some_and(|function| !has_binary(function, bpc_parser::ast::BinaryOp::ShiftRight,))
    );
    let wide = program
        .functions
        .iter()
        .find(|function| function.name == "wide");
    assert!(
        wide.is_some_and(|function| has_binary(function, bpc_parser::ast::BinaryOp::ShiftRight,))
    );
}

#[test]
fn keeps_division_by_zero_for_runtime_fault() {
    let program = optimized("fn main() { let z: i64 = 0; let y: i64 = 10 / z; print_i64(y); }");
    let main = main_function(&program);
    assert!(has_binary(main, bpc_parser::ast::BinaryOp::Divide));
}

#[test]
fn folds_casts_with_truncation() {
    let program = optimized("fn main() { let a: i8 = (200 + 100) as i8; print_i64(a as i64); }");
    let main = main_function(&program);
    let has_44 = main
        .blocks
        .iter()
        .flat_map(|block| &block.instrs)
        .any(|instr| {
            matches!(
                instr,
                MirInstr::Const {
                    value: crate::MirConst::Int(44),
                    ..
                }
            )
        });
    assert!(has_44);
}

#[test]
fn hoists_loop_invariants_into_preheader() {
    let program = optimized(
        "fn loop_inv(k: i64) -> i64 { var i: i64 = 0 var s: i64 = 0 while i < 4 { s += i + k * 3 i += 1 } return s }\nfn main() { print_i64(loop_inv(7)) }",
    );
    let function = program
        .functions
        .iter()
        .find(|function| function.name == "loop_inv")
        .expect("function");
    let has_multiply = function.blocks.first().is_some_and(|block| {
        block.instrs.iter().any(|instr| {
            matches!(
                instr,
                MirInstr::Binary {
                    op: bpc_parser::ast::BinaryOp::Multiply,
                    ..
                }
            )
        })
    });
    assert!(has_multiply);
}

#[test]
fn keeps_variant_and_trapping_instructions_in_loop() {
    let program = optimized(
        "fn loop_body(k: i64) -> i64 { var i: i64 = 0 var s: i64 = 0 while i < 4 { let m: i64 = i * k let d: i64 = 100 / (k + 1) s += m + d i += 1 } return s }\nfn main() { print_i64(loop_body(7)) }",
    );
    let function = program
        .functions
        .iter()
        .find(|function| function.name == "loop_body")
        .expect("function");
    let entry = function.blocks.first().expect("entry");
    assert!(!entry.instrs.iter().any(|instr| matches!(
        instr,
        MirInstr::Binary {
            op: bpc_parser::ast::BinaryOp::Multiply | bpc_parser::ast::BinaryOp::Divide,
            ..
        }
    )));
    let loop_has_both = function.blocks.iter().skip(1).any(|block| {
        let multiply = block.instrs.iter().any(|instr| {
            matches!(
                instr,
                MirInstr::Binary {
                    op: bpc_parser::ast::BinaryOp::Multiply,
                    ..
                }
            )
        });
        let divide = block.instrs.iter().any(|instr| {
            matches!(
                instr,
                MirInstr::Binary {
                    op: bpc_parser::ast::BinaryOp::Divide,
                    ..
                }
            )
        });
        multiply && divide
    });
    assert!(loop_has_both);
}
