use crate::{MirInstr, MirProgram, optimize_program, verify_program};
use bpc_parser::parse_program;
use bpc_resolver::resolve_program;
use bpc_typecheck::{Ty, check_program};

fn optimized(source: &str) -> MirProgram {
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
    let mut program = match crate::lower_program(&hir, &bir, "test.bplus") {
        Ok(mir) => mir,
        Err(error) => panic!("mir failed: {:?}", error.diagnostics()),
    };
    optimize_program(&mut program);
    if let Err(error) = verify_program(&program, "test.bplus") {
        panic!("verify failed: {:?}", error.diagnostics());
    }
    program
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
