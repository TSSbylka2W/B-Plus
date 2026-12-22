use crate::ids::{MirBlockId, MirSlotId, MirVReg};
use crate::ir::{
    MirBlock, MirConst, MirFunction, MirInstr, MirProgram, MirSlot, MirTerminator, MirVRegInfo,
};
use bpc_parser::ast::BinaryOp;
use bpc_parser::parse_program;
use bpc_resolver::resolve_program;
use bpc_typecheck::{IntKind, Ty, check_program};

pub fn lower_raw(source: &str) -> MirProgram {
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

pub fn optimized(source: &str) -> MirProgram {
    let mut program = lower_raw(source);
    crate::optimize_program(&mut program);
    if let Err(error) = crate::verify_program(&program, "test.bplus") {
        panic!("verify failed: {:?}", error.diagnostics());
    }
    program
}

pub fn function<'a>(program: &'a MirProgram, name: &str) -> &'a MirFunction {
    let Some(function) = program.functions.iter().find(|item| item.name == name) else {
        panic!("missing function {name}");
    };
    function
}

fn has_binary(function: &MirFunction, op: BinaryOp) -> bool {
    function.blocks.iter().any(|block| {
        block
            .instrs
            .iter()
            .any(|instr| matches!(instr, MirInstr::Binary { op: other, .. } if *other == op))
    })
}

fn int_vregs(count: usize) -> Vec<MirVRegInfo> {
    vec![
        MirVRegInfo {
            ty: Ty::Int(IntKind::I64),
            unique: false,
            disjoint: false
        };
        count
    ]
}

fn small_function(vregs: usize, instrs: Vec<MirInstr>, ret: MirVReg) -> MirFunction {
    let slot = MirSlot {
        bytes: 8,
        align: 8,
        unique: false,
        disjoint: false,
    };
    MirFunction {
        id: bpc_hir::FunctionId::new(0),
        def: bpc_resolver::DefId::new(0),
        name: "small".to_owned(),
        params: Vec::new(),
        param_ranges: Vec::new(),
        param_min_lengths: Vec::new(),
        return_range: None,
        total: false,
        secret: false,
        sret: None,
        return_type: Ty::Int(IntKind::I64),
        vregs: int_vregs(vregs),
        slots: vec![slot.clone(), slot],
        blocks: vec![MirBlock {
            instrs,
            terminator: Some(MirTerminator::Return(Some(ret))),
        }],
        entry: MirBlockId::new(0),
    }
}

#[test]
fn reduces_power_of_two_division_from_declared_range() {
    let program = optimized(
        "#[total] fn arith(x: i64[0..100]) -> i64 { return x / 2 + x % 8 }\nfn runtime_div(x: i64) -> i64 { return x / 2 }\nfn main() { print_i64(arith(80)); print_i64(runtime_div(9)) }",
    );
    let arith = function(&program, "arith");
    assert!(!has_binary(arith, BinaryOp::Divide));
    assert!(!has_binary(arith, BinaryOp::Remainder));
    assert!(has_binary(arith, BinaryOp::ShiftRight));
    assert!(has_binary(arith, BinaryOp::BitAnd));
    let runtime = function(&program, "runtime_div");
    assert!(has_binary(runtime, BinaryOp::Divide));
}

#[test]
fn folds_branch_proven_by_declared_range() {
    let program = optimized(
        "#[total] fn positive(x: i64[1..10]) -> i64 { if x > 0 { return 1 } return 2 }\nfn main() { print_i64(positive(5)) }",
    );
    let positive = function(&program, "positive");
    let branches = positive
        .blocks
        .iter()
        .filter(|block| matches!(block.terminator, Some(MirTerminator::Branch { .. })))
        .count();
    assert_eq!(branches, 0);
}

#[test]
fn inlines_non_capturing_closure_body() {
    let program =
        optimized("fn main() { let f: fn(i64) -> i64 = |x: i64| x * 3; print_i64(f(14)) }");
    let main = function(&program, "main");
    let leftover = main
        .blocks
        .iter()
        .flat_map(|block| &block.instrs)
        .any(|instr| {
            matches!(
                instr,
                MirInstr::FuncAddr { function, .. }
                    if !program.builtins.iter().any(|(id, _)| id == function)
            )
        });
    assert!(!leftover);
    let folded = main
        .blocks
        .iter()
        .flat_map(|block| &block.instrs)
        .any(|instr| {
            matches!(
                instr,
                MirInstr::Const {
                    value: MirConst::Int(42),
                    ..
                }
            )
        });
    assert!(has_binary(main, BinaryOp::Multiply) || folded);
}

#[test]
fn simplifies_merged_and_zero_offsets() {
    let v0 = MirVReg::new(0);
    let v1 = MirVReg::new(1);
    let v2 = MirVReg::new(2);
    let v3 = MirVReg::new(3);
    let v4 = MirVReg::new(4);
    let instrs = vec![
        MirInstr::SlotAddr {
            dest: v0,
            slot: MirSlotId::new(0),
        },
        MirInstr::Offset {
            dest: v1,
            base: v0,
            bytes: 8,
        },
        MirInstr::Offset {
            dest: v2,
            base: v1,
            bytes: 16,
        },
        MirInstr::Const {
            dest: v3,
            value: MirConst::Int(0),
        },
        MirInstr::Index {
            dest: v4,
            base: v2,
            index: v3,
            scale: 8,
        },
    ];
    let mut function = small_function(5, instrs, v4);
    crate::opt_chain::simplify_address_chains(&mut function);
    let kept = &function.blocks[0].instrs;
    let merged = kept.iter().any(|instr| {
        matches!(
            instr,
            MirInstr::Offset {
                dest,
                base,
                bytes: 24
            } if *dest == v2 && *base == v0
        )
    });
    let zero_index = kept.iter().any(|instr| {
        matches!(
            instr,
            MirInstr::Copy { dest, source } if *dest == v4 && *source == v2
        )
    });
    assert!(merged);
    assert!(zero_index);
}

#[test]
fn forwards_loads_across_non_aliasing_slots() {
    let v0 = MirVReg::new(0);
    let v1 = MirVReg::new(1);
    let v2 = MirVReg::new(2);
    let v3 = MirVReg::new(3);
    let v4 = MirVReg::new(4);
    let v5 = MirVReg::new(5);
    let v6 = MirVReg::new(6);
    let v7 = MirVReg::new(7);
    let ty = Ty::Int(IntKind::I64);
    let instrs = vec![
        MirInstr::SlotAddr {
            dest: v0,
            slot: MirSlotId::new(0),
        },
        MirInstr::Const {
            dest: v1,
            value: MirConst::Int(7),
        },
        MirInstr::Store {
            address: v0,
            value: v1,
            ty: ty.clone(),
        },
        MirInstr::Load {
            dest: v2,
            address: v0,
            ty: ty.clone(),
        },
        MirInstr::SlotAddr {
            dest: v3,
            slot: MirSlotId::new(1),
        },
        MirInstr::Store {
            address: v3,
            value: v1,
            ty: ty.clone(),
        },
        MirInstr::Load {
            dest: v4,
            address: v0,
            ty: ty.clone(),
        },
        MirInstr::Load {
            dest: v5,
            address: v3,
            ty: ty.clone(),
        },
        MirInstr::Const {
            dest: v6,
            value: MirConst::Int(9),
        },
        MirInstr::Store {
            address: v0,
            value: v6,
            ty: ty.clone(),
        },
        MirInstr::Load {
            dest: v7,
            address: v0,
            ty,
        },
    ];
    let mut function = small_function(8, instrs, v7);
    crate::opt_mem::forward_memory(&mut function);
    let kept = &function.blocks[0].instrs;
    assert!(
        !kept
            .iter()
            .any(|instr| matches!(instr, MirInstr::Load { .. }))
    );
    let forwarded = |dest: MirVReg, source: MirVReg| {
        kept.iter().any(|instr| {
            matches!(instr, MirInstr::Copy { dest: d, source: s } if *d == dest && *s == source)
        })
    };
    assert!(forwarded(v2, v1));
    assert!(forwarded(v4, v1));
    assert!(forwarded(v5, v1));
    assert!(forwarded(v7, v6));
}
