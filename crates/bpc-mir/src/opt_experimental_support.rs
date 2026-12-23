use crate::ids::{MirBlockId, MirVReg};
use crate::ir::{MirBlock, MirConst, MirFunction, MirInstr, MirTerminator, MirVRegInfo};
use bpc_parser::ast::{BinaryOp, UnaryOp};
use bpc_typecheck::{IntKind, Ty};

pub fn reg(index: usize) -> MirVReg {
    MirVReg::new(index)
}

pub fn binary(dest: usize, op: BinaryOp, left: usize, right: usize) -> MirInstr {
    MirInstr::Binary {
        dest: reg(dest),
        op,
        left: reg(left),
        right: reg(right),
    }
}

pub fn unary_not(dest: usize, operand: usize) -> MirInstr {
    MirInstr::Unary {
        dest: reg(dest),
        op: UnaryOp::BitNot,
        operand: reg(operand),
    }
}

pub fn constant(dest: usize, value: i64) -> MirInstr {
    MirInstr::Const {
        dest: reg(dest),
        value: MirConst::Int(value.cast_unsigned()),
    }
}

pub fn int_function(
    params: usize,
    ranges: Vec<Option<(i64, i64)>>,
    vregs: usize,
    instrs: Vec<MirInstr>,
    ret: MirVReg,
) -> MirFunction {
    let ty = Ty::Int(IntKind::I64);
    MirFunction {
        id: bpc_hir::FunctionId::new(0),
        def: bpc_resolver::DefId::new(0),
        name: "experimental".to_owned(),
        params: (0..params).map(reg).collect(),
        param_ranges: ranges,
        param_min_lengths: vec![None; params],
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
            vregs
        ],
        slots: Vec::new(),
        blocks: vec![MirBlock {
            instrs,
            terminator: Some(MirTerminator::Return(Some(ret))),
        }],
        entry: MirBlockId::new(0),
    }
}
