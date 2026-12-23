use crate::ids::{MirBlockId, MirVReg};
use crate::ir::{MirBlock, MirFunction, MirInstr, MirTerminator};
use crate::opt_prefetch::{Access, DISTANCE, LoopShape};
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::{IntKind, Ty};

fn fresh(function: &mut MirFunction, ty: Ty) -> MirVReg {
    let index = function.vregs.len();
    function.vregs.push(crate::ir::MirVRegInfo::plain(ty));
    MirVReg::new(index)
}

pub fn insert_prefetch(
    function: &mut MirFunction,
    block_index: usize,
    position: usize,
    original: &MirBlock,
    shape: &LoopShape,
    access: Access,
) {
    let continuation = function.blocks.len();
    let guarded = continuation + 1;
    let mut guard_instrs = original.instrs[..position].to_vec();
    let distance = fresh(function, Ty::Int(IntKind::I64));
    guard_instrs.push(MirInstr::Const {
        dest: distance,
        value: crate::ir::MirConst::Int(DISTANCE),
    });
    let next = fresh(function, Ty::Int(IntKind::I64));
    guard_instrs.push(MirInstr::Binary {
        dest: next,
        op: BinaryOp::Add,
        left: shape.index,
        right: distance,
    });
    let condition = fresh(function, Ty::Bool);
    let op = if shape.strict {
        BinaryOp::Less
    } else {
        BinaryOp::LessEqual
    };
    guard_instrs.push(MirInstr::Binary {
        dest: condition,
        op,
        left: next,
        right: shape.end,
    });
    if let Some(block) = function.blocks.get_mut(block_index) {
        block.instrs = guard_instrs;
        block.terminator = Some(MirTerminator::Branch {
            condition,
            then_block: MirBlockId::new(guarded),
            else_block: MirBlockId::new(continuation),
        });
    }
    function.blocks.push(MirBlock {
        instrs: original.instrs[position..].to_vec(),
        terminator: original.terminator.clone(),
    });
    let mut prefetch_instrs = Vec::new();
    let address = build_future_address(function, &mut prefetch_instrs, next, access);
    prefetch_instrs.push(MirInstr::Prefetch {
        address,
        locality: 3,
    });
    function.blocks.push(MirBlock {
        instrs: prefetch_instrs,
        terminator: Some(MirTerminator::Goto(MirBlockId::new(continuation))),
    });
}

fn build_future_address(
    function: &mut MirFunction,
    instrs: &mut Vec<MirInstr>,
    next: MirVReg,
    access: Access,
) -> MirVReg {
    let ptr = || Ty::Int(IntKind::U64);
    match access {
        Access::Direct { base, scale } => {
            let address = fresh(function, ptr());
            instrs.push(MirInstr::Index {
                dest: address,
                base,
                index: next,
                scale,
            });
            address
        }
        Access::Indirect {
            index_base,
            index_scale,
            index_ty,
            value_base,
            value_scale,
        } => {
            let index_address = fresh(function, ptr());
            instrs.push(MirInstr::Index {
                dest: index_address,
                base: index_base,
                index: next,
                scale: index_scale,
            });
            let loaded_index = fresh(function, index_ty.clone());
            instrs.push(MirInstr::Load {
                dest: loaded_index,
                address: index_address,
                ty: index_ty,
            });
            let address = fresh(function, ptr());
            instrs.push(MirInstr::Index {
                dest: address,
                base: value_base,
                index: loaded_index,
                scale: value_scale,
            });
            address
        }
    }
}
