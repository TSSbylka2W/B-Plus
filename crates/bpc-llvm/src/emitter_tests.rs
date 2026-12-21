use crate::emit;
use bpc_hir::FunctionId;
use bpc_mir::{
    MirBlock, MirBlockId, MirConst, MirFunction, MirInstr, MirProgram, MirSlot, MirSlotId,
    MirTerminator, MirVReg, MirVRegInfo,
};
use bpc_parser::ast::Program;
use bpc_resolver::Resolution;
use bpc_typecheck::{CheckedProgram, IntKind, Ty};

fn parse(source: &str) -> Program {
    match bpc_parser::parse_program(source, "test.bplus") {
        Ok(program) => program,
        Err(error) => panic!("parse failed: {:?}", error.diagnostics()),
    }
}
fn resolve(program: &Program) -> Resolution {
    match bpc_resolver::resolve_program(program, "test.bplus") {
        Ok(resolution) => resolution,
        Err(error) => panic!("resolve failed: {:?}", error.diagnostics()),
    }
}
fn check(program: &Program, resolution: &Resolution) -> CheckedProgram {
    match bpc_typecheck::check_program(program, resolution, "test.bplus") {
        Ok(checked) => checked,
        Err(error) => panic!("typecheck failed: {:?}", error.diagnostics()),
    }
}
pub fn lower(source: &str) -> MirProgram {
    let parsed = parse(source);
    let resolution = resolve(&parsed);
    let checked = check(&parsed, &resolution);
    let analysis = match bpc_strict::check_strict_with_analysis(
        &parsed,
        &resolution,
        &checked,
        "test.bplus",
    ) {
        Ok(analysis) => analysis,
        Err(error) => panic!("strict failed: {:?}", error.diagnostics()),
    };
    let hir = match bpc_hir::lower_program_with_proven_indices(
        &parsed,
        &resolution,
        &checked,
        "test.bplus",
        analysis.proven_indices(),
    ) {
        Ok(hir) => hir,
        Err(error) => panic!("hir failed: {:?}", error.diagnostics()),
    };
    let bir = match bpc_bir::lower_program(&hir, "test.bplus") {
        Ok(bir) => bir,
        Err(error) => panic!("bir failed: {:?}", error.diagnostics()),
    };
    let mut mir = match bpc_mir::lower_program(&hir, &bir, "test.bplus") {
        Ok(mir) => mir,
        Err(error) => panic!("mir failed: {:?}", error.diagnostics()),
    };
    bpc_mir::optimize_program(&mut mir);
    if let Err(error) = bpc_mir::verify_program(&mir, "test.bplus") {
        panic!("verify failed: {:?}", error.diagnostics());
    }
    mir
}
pub fn ir(source: &str) -> String {
    let program = lower(source);
    match emit(&program) {
        Ok(text) => text,
        Err(error) => panic!("emit failed: {error}"),
    }
}
#[test]
fn emits_nsw_nuw_range_and_total_attributes() {
    let text = ir("#[total]\n\
         #[secret]\n\
         fn blend(x: i64[0..32], y: i64[0..32]) -> i64[1..1025] {\n\
             return (x * y) + 1\n\
         }\n\
         fn main() {\n\
             print_i64(blend(7, 9))\n\
         }\n");
    assert!(text.contains("mul nuw nsw i64"), "{text}");
    assert!(text.contains("add nuw nsw i64"), "{text}");
    assert!(
        text.contains("define internal fastcc noundef range(i64 1, 1025) i64 @fn_"),
        "{text}"
    );
    assert!(text.contains("i64 noundef range(i64 0, 32) %p0"), "{text}");
    assert!(text.contains("i64 noundef range(i64 0, 32) %p1"), "{text}");
    assert!(
        text.contains(
            "#0 = { nounwind willreturn \"target-features\"=\"+avx2,+bmi2,+popcnt,+aes\" }"
        ),
        "{text}"
    );
}
#[test]
fn emits_range_metadata_on_direct_calls() {
    use std::fmt::Write as _;
    let mut body = String::new();
    for value in 1..=9 {
        let _ = writeln!(body, "    if x == {value} {{ acc += {value} }}");
    }
    let source = format!(
        "#[total]\n\
         #[secret]\n\
         fn spread(x: i64[0..32], y: i64[0..32]) -> i64[1..2049] {{\n\
             var acc: i64 = 1\n\
         {body}    return acc + y\n\
         }}\n\
         fn main() {{\n\
             print_i64(spread(5, 7))\n\
         }}\n"
    );
    let text = ir(&source);
    assert!(
        text.contains("define internal fastcc noundef range(i64 1, 2049) i64 @fn_"),
        "{text}"
    );
    assert!(text.contains(", !range !"), "{text}");
    assert!(text.contains("!0 = !{i64 1, i64 2049}"), "{text}");
}
#[test]
fn emits_noalias_params_and_slot_alias_metadata() {
    let text = ir("#[secret]\n\
         fn add_to(x: &mut i64, y: &mut i64) {\n\
             *x = *x + *y\n\
         }\n\
         fn main() {\n\
             var a: i64 = 1\n\
             var b: i64 = 2\n\
             add_to(&mut a, &mut b)\n\
             add_to(&mut a, &mut b)\n\
             print_i64(a + b)\n\
         }\n");
    assert!(
        text.contains("ptr noalias nonnull align 8 dereferenceable(8) %p0"),
        "{text}"
    );
    assert!(
        text.contains("ptr noalias nonnull align 8 dereferenceable(8) %p1"),
        "{text}"
    );
    assert!(text.contains("!alias.scope !"), "{text}");
    assert!(text.contains("!noalias !"), "{text}");
    assert!(text.contains("distinct !{!"), "{text}");
}

#[test]
fn emits_noalias_memory_alloc_results() {
    let text = ir("fn main() {\n\
             let p: i64 = mem_alloc(16)\n\
             if p != 0 {\n\
                 mem_free(p)\n\
             }\n\
         }\n");
    assert!(
        text.contains("call fastcc align 64 noalias ptr @bpc_rt_mem_alloc(i64"),
        "{text}"
    );
    assert!(
        text.contains("define fastcc align 64 noalias ptr @bpc_rt_mem_alloc(i64"),
        "{text}"
    );
}

#[test]
fn emits_bool_range_metadata_on_loads() {
    let text = ir("fn check(p: &bool) -> i64 {\n\
             if *p {\n\
                 return 1\n\
             }\n\
             return 0\n\
         }\n\
         fn main() {\n\
             var flag: bool = true\n\
             print_i64(check(&flag))\n\
         }\n");
    assert!(text.contains("load i8, ptr"), "{text}");
    assert!(text.contains("!range !"), "{text}");
    assert!(text.contains("!{i8 0, i8 2}"), "{text}");
}

fn int_info() -> MirVRegInfo {
    MirVRegInfo {
        ty: Ty::Int(IntKind::I64),
    }
}

fn main_function(
    instrs: Vec<MirInstr>,
    vregs: Vec<MirVRegInfo>,
    slots: Vec<MirSlot>,
) -> MirFunction {
    MirFunction {
        id: FunctionId::new(0),
        def: bpc_resolver::DefId::new(0),
        name: "__bpc_main".to_owned(),
        params: Vec::new(),
        param_ranges: Vec::new(),
        param_min_lengths: Vec::new(),
        return_range: None,
        total: false,
        secret: false,
        sret: None,
        return_type: Ty::Int(IntKind::I64),
        vregs,
        slots,
        blocks: vec![MirBlock {
            instrs,
            terminator: Some(MirTerminator::Return(Some(MirVReg::new(3)))),
        }],
        entry: MirBlockId::new(0),
    }
}

fn bounds_program(proven: bool) -> MirProgram {
    let mut vregs = vec![int_info(), int_info(), int_info(), int_info()];
    let mut instrs = Vec::new();
    if proven {
        instrs.push(MirInstr::Const {
            dest: MirVReg::new(1),
            value: MirConst::Int(2),
        });
    } else {
        vregs[0] = MirVRegInfo {
            ty: Ty::Int(IntKind::U64),
        };
        instrs.push(MirInstr::SlotAddr {
            dest: MirVReg::new(0),
            slot: MirSlotId::new(0),
        });
        instrs.push(MirInstr::Load {
            dest: MirVReg::new(1),
            address: MirVReg::new(0),
            ty: Ty::Int(IntKind::I64),
        });
    }
    instrs.push(MirInstr::Const {
        dest: MirVReg::new(2),
        value: MirConst::Int(4),
    });
    instrs.push(MirInstr::BoundsCheck {
        index: MirVReg::new(1),
        length: MirVReg::new(2),
    });
    instrs.push(MirInstr::Const {
        dest: MirVReg::new(3),
        value: MirConst::Int(7),
    });
    let slots = if proven {
        Vec::new()
    } else {
        vec![MirSlot { bytes: 8, align: 8 }]
    };
    MirProgram {
        globals: Vec::new(),
        functions: vec![main_function(instrs, vregs, slots)],
        builtins: Vec::new(),
    }
}

#[test]
fn omits_proven_bounds_checks() {
    let program = bounds_program(true);
    let text = match emit(&program) {
        Ok(text) => text,
        Err(error) => panic!("emit failed: {error}"),
    };
    assert!(!text.contains("abort"), "{text}");
    assert!(!text.contains("icmp ult"), "{text}");
    assert!(!text.contains("unreachable"), "{text}");
}

#[test]
fn emits_bounds_failure_abort_for_unproven_checks() {
    let program = bounds_program(false);
    let text = match emit(&program) {
        Ok(text) => text,
        Err(error) => panic!("emit failed: {error}"),
    };
    assert!(text.contains("icmp ult i64"), "{text}");
    assert!(text.contains("call void @abort()"), "{text}");
    assert!(text.contains("unreachable"), "{text}");
    assert!(text.contains("declare void @abort()"), "{text}");
    assert!(
        text.contains("!{!\"branch_weights\", i32 2000, i32 1}"),
        "{text}"
    );
    assert!(text.contains("!prof !"), "{text}");
}

#[test]
fn reports_missing_entry_point() {
    let program = MirProgram {
        globals: Vec::new(),
        functions: Vec::new(),
        builtins: Vec::new(),
    };
    let result = emit(&program);
    assert!(result.is_err());
}
