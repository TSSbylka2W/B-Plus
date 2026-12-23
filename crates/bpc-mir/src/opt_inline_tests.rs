use crate::ir::MirVRegInfo;
use crate::{MirFunction, MirInstr, MirProgram, MirVReg, optimize_program, verify_program};
use bpc_parser::parse_program;
use bpc_resolver::resolve_program;
use bpc_typecheck::{Ty, check_program};
use std::collections::HashSet;

fn raw(source: &str) -> MirProgram {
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
    let mut program = raw(source);
    optimize_program(&mut program);
    if let Err(error) = verify_program(&program, "test.bplus") {
        panic!("verify failed: {:?}", error.diagnostics());
    }
    program
}

fn main_function(program: &MirProgram) -> &MirFunction {
    let Some(main) = program.functions.iter().find(|item| item.name == "main") else {
        panic!("main function");
    };
    main
}

fn user_calls(program: &MirProgram, function: &MirFunction) -> usize {
    let builtins: HashSet<_> = program.builtins.iter().map(|(id, _)| *id).collect();
    let resolved = crate::opt_inline::resolve_functions(function);
    function
        .blocks
        .iter()
        .flat_map(|block| &block.instrs)
        .filter(|instr| match instr {
            MirInstr::Call { callee, .. } => resolved
                .get(callee)
                .is_some_and(|id| !builtins.contains(id)),
            _ => false,
        })
        .count()
}

const CALL_CHAIN: &str = "fn leaf(x: i64) -> i64 { return x * 3 + 1 }\n\
fn mid(x: i64) -> i64 { return leaf(x) + leaf(x) }\n\
fn top(x: i64) -> i64 { return mid(x) - 2 }\n\
fn main() { print_i64(top(5)) }\n";

#[test]
fn early_inline_removes_nested_known_calls() {
    let mut program = raw(CALL_CHAIN);
    crate::opt_telemetry::reset_opt_report();
    crate::opt_inline::inline_program(&mut program);
    assert_eq!(user_calls(&program, main_function(&program)), 0);
    if let Err(error) = verify_program(&program, "test.bplus") {
        panic!("verify failed: {:?}", error.diagnostics());
    }
    let report = crate::opt_telemetry::take_opt_report();
    let Some(stats) = report.passes.get("inline") else {
        panic!("inline stats");
    };
    assert!(stats.applied >= 4, "applied {}", stats.applied);
}

#[test]
fn optimized_program_inlines_chain_into_main() {
    let program = optimized(CALL_CHAIN);
    assert_eq!(user_calls(&program, main_function(&program)), 0);
}

#[test]
fn inline_rejects_direct_and_mutual_recursion_with_telemetry() {
    let direct = "fn fact(n: i64) -> i64 { if n <= 1 { return 1 } return n * fact(n - 1) }\nfn main() { print_i64(fact(5)) }\n";
    let mut program = raw(direct);
    crate::opt_telemetry::reset_opt_report();
    crate::opt_inline::inline_program(&mut program);
    assert_eq!(user_calls(&program, main_function(&program)), 1);
    let report = crate::opt_telemetry::take_opt_report();
    let Some(stats) = report.passes.get("inline") else {
        panic!("inline stats");
    };
    assert!(stats.skip_reasons.get("recursion").copied().unwrap_or(0) >= 1);
    let mutual = "fn a(n: i64) -> i64 { if n <= 0 { return 0 } return b(n - 1) }\nfn b(n: i64) -> i64 { if n <= 0 { return 1 } return a(n - 1) }\nfn main() { print_i64(a(4)) }\n";
    let mut program = raw(mutual);
    crate::opt_telemetry::reset_opt_report();
    crate::opt_inline::inline_program(&mut program);
    assert_eq!(user_calls(&program, main_function(&program)), 1);
    let report = crate::opt_telemetry::take_opt_report();
    let Some(stats) = report.passes.get("inline") else {
        panic!("inline stats");
    };
    assert!(stats.skip_reasons.get("recursion").copied().unwrap_or(0) >= 3);
}

#[test]
fn remaps_scan_eq_and_slots_when_inlining() {
    let program = optimized(
        "fn group(b: u8) -> i64 { var bytes: [16]u8 = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16] return (bytes.scan_eq(b) as i64) & 65535 }\nfn main() { print_i64(group(3)) }",
    );
    let Some(main) = program
        .functions
        .iter()
        .find(|function| function.name == "main")
    else {
        panic!("main function");
    };
    let scan = main.blocks.iter().find_map(|block| {
        block.instrs.iter().find_map(|instr| match instr {
            MirInstr::ScanEq { dest, .. } => Some(*dest),
            _ => None,
        })
    });
    let Some(dest) = scan else {
        panic!("scan_eq was not inlined into main");
    };
    let is_mask = main
        .vregs
        .get(dest.index())
        .is_some_and(|info| matches!(info.ty, Ty::Int(bpc_typecheck::IntKind::U32)));
    assert!(is_mask, "scan_eq destination was not remapped");
}

fn inline_stats(program: &mut MirProgram) -> crate::PassStats {
    crate::opt_telemetry::reset_opt_report();
    crate::opt_inline::inline_program(program);
    let report = crate::opt_telemetry::take_opt_report();
    report.passes.get("inline").cloned().unwrap_or_default()
}

fn function_id(program: &MirProgram, name: &str) -> bpc_hir::FunctionId {
    program
        .functions
        .iter()
        .find(|function| function.name == name)
        .map(|function| function.id)
        .expect("function id")
}

fn function_mut<'a>(program: &'a mut MirProgram, name: &str) -> &'a mut MirFunction {
    program
        .functions
        .iter_mut()
        .find(|function| function.name == name)
        .expect("function")
}

#[test]
fn inline_skips_oversized_callees() {
    let mut source = String::from("fn big(x: i64) -> i64 {\n var a: i64 = x\n");
    for _ in 0..200 {
        source.push_str("a += 1\n");
    }
    source.push_str("return a\n}\nfn main() { print_i64(big(1)) }\n");
    let mut program = raw(&source);
    let stats = inline_stats(&mut program);
    assert!(
        stats.skip_reasons.get("too_large").copied().unwrap_or(0) >= 1,
        "{stats:?}"
    );
    assert_eq!(user_calls(&program, main_function(&program)), 1);
}

#[test]
fn inline_records_limit_when_call_budget_exhausted() {
    let mut source =
        String::from("fn inc(x: i64) -> i64 { return x + 1 }\nfn main() {\n var s: i64 = 0\n");
    let calls = crate::opt_inline::MAX_INLINE_PER_FUNCTION * crate::opt_inline::MAX_ROUNDS + 1;
    for _ in 0..calls {
        source.push_str("s += inc(1)\n");
    }
    source.push_str("print_i64(s)\n}\n");
    let mut program = raw(&source);
    let stats = inline_stats(&mut program);
    assert!(
        stats.skip_reasons.get("limit").copied().unwrap_or(0) >= 1,
        "{stats:?}"
    );
    assert_eq!(user_calls(&program, main_function(&program)), 1);
}

#[test]
fn inline_skips_callees_with_opaque_instructions() {
    let mut program =
        raw("fn op(x: i64) -> i64 { return x + 1 }\nfn main() { print_i64(op(1)) }\n");
    let callee = function_mut(&mut program, "op");
    let dest = callee.params[0];
    callee.blocks[0].instrs.insert(
        0,
        MirInstr::Opaque {
            dest,
            name: "custom".to_owned(),
            def: None,
        },
    );
    let stats = inline_stats(&mut program);
    assert!(
        stats.skip_reasons.get("Opaque").copied().unwrap_or(0) >= 1,
        "{stats:?}"
    );
    assert_eq!(user_calls(&program, main_function(&program)), 1);
}

#[test]
fn inline_records_unresolved_callee() {
    let mut program = raw("fn id(x: i64) -> i64 { return x }\nfn main() { print_i64(id(1)) }\n");
    let id = function_id(&program, "id");
    let main = function_mut(&mut program, "main");
    let resolved = crate::opt_inline::resolve_functions(main);
    let fresh = MirVReg::new(main.vregs.len());
    main.vregs.push(MirVRegInfo {
        ty: Ty::Int(bpc_typecheck::IntKind::I64),
        unique: false,
        disjoint: false,
    });
    let mut rewritten = false;
    for block in &mut main.blocks {
        for instr in &mut block.instrs {
            if let MirInstr::Call { callee, .. } = instr
                && resolved.get(callee) == Some(&id)
            {
                *callee = fresh;
                rewritten = true;
            }
        }
    }
    assert!(rewritten);
    let stats = inline_stats(&mut program);
    assert!(
        stats.skip_reasons.get("unresolved").copied().unwrap_or(0) >= 1,
        "{stats:?}"
    );
}

#[test]
fn inline_records_argument_mismatch() {
    let mut program = raw("fn id(x: i64) -> i64 { return x }\nfn main() { print_i64(id(1)) }\n");
    let id = function_id(&program, "id");
    let main = function_mut(&mut program, "main");
    let resolved = crate::opt_inline::resolve_functions(main);
    let mut popped = false;
    for block in &mut main.blocks {
        for instr in &mut block.instrs {
            if let MirInstr::Call { callee, args, .. } = instr
                && resolved.get(callee) == Some(&id)
            {
                args.pop();
                popped = true;
            }
        }
    }
    assert!(popped);
    let stats = inline_stats(&mut program);
    assert!(
        stats
            .skip_reasons
            .get("argument_mismatch")
            .copied()
            .unwrap_or(0)
            >= 1,
        "{stats:?}"
    );
    assert_eq!(user_calls(&program, main_function(&program)), 1);
}
