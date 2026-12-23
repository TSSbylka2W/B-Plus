use crate::ids::{MirBlockId, MirVReg};
use crate::ir::{MirBlock, MirFunction, MirInstr, MirTerminator, MirVRegInfo};
use crate::opt_bilinear::reduce_bilinear;
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::{IntKind, Ty};

fn reg(index: usize) -> MirVReg {
    MirVReg::new(index)
}

fn binary(dest: usize, op: BinaryOp, left: usize, right: usize) -> MirInstr {
    MirInstr::Binary {
        dest: reg(dest),
        op,
        left: reg(left),
        right: reg(right),
    }
}

fn mul_add_function() -> MirFunction {
    let mut instrs = Vec::new();
    for cell in 0..4 {
        let base = 8 + cell * 2;
        let row = cell / 2;
        let col = cell % 2;
        for k in 0..2 {
            let a = row * 2 + k;
            let b = 4 + col + k * 2;
            instrs.push(binary(base + k, BinaryOp::Multiply, a, b));
        }
        instrs.push(binary(16 + cell, BinaryOp::Add, base, base + 1));
    }
    instrs.push(binary(20, BinaryOp::Add, 16, 17));
    instrs.push(binary(21, BinaryOp::Add, 18, 19));
    instrs.push(binary(22, BinaryOp::Add, 20, 21));
    instrs.push(binary(23, BinaryOp::Add, 22, 16));
    let ty = Ty::Int(IntKind::I64);
    MirFunction {
        id: bpc_hir::FunctionId::new(0),
        def: bpc_resolver::DefId::new(0),
        name: "matmul".to_owned(),
        params: Vec::new(),
        param_ranges: Vec::new(),
        param_min_lengths: Vec::new(),
        return_range: None,
        total: false,
        secret: false,
        algebra: bpc_hir::AlgebraMode::None,
        neuro_flags: bpc_hir::NeuroFlags::NONE,
        sret: None,
        return_type: ty.clone(),
        vregs: vec![
            MirVRegInfo {
                ty,
                unique: false,
                disjoint: false
            };
            24
        ],
        slots: Vec::new(),
        blocks: vec![MirBlock {
            instrs,
            terminator: Some(MirTerminator::Return(Some(reg(23)))),
        }],
        entry: MirBlockId::new(0),
    }
}

#[test]
fn strassen_rewrites_two_by_two_bilinear_block() {
    let mut function = mul_add_function();
    reduce_bilinear(&mut function);
    let instrs = &function.blocks[0].instrs;
    let muls = instrs
        .iter()
        .filter(|instr| {
            matches!(
                instr,
                MirInstr::Binary {
                    op: BinaryOp::Multiply,
                    ..
                }
            )
        })
        .count();
    assert_eq!(muls, 7);
    assert!(crate::verify::verify_one(&function));
}

#[test]
fn small_non_matrix_block_is_left_alone() {
    let ty = Ty::Int(IntKind::I64);
    let mut function = mul_add_function();
    function.blocks[0].instrs.truncate(11);
    function.blocks[0].terminator = Some(MirTerminator::Return(Some(reg(16))));
    function.vregs.truncate(20);
    let before = function.blocks[0].instrs.clone();
    reduce_bilinear(&mut function);
    assert_eq!(function.blocks[0].instrs, before);
    assert_eq!(function.vregs.len(), 20);
    assert_eq!(ty, function.return_type);
}
