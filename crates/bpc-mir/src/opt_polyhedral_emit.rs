use crate::ids::{MirBlockId, MirVReg};
use crate::ir::{MirBlock, MirConst, MirFunction, MirInstr, MirTerminator, MirVRegInfo};
use crate::opt_polyhedral_nest::Level;
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::{IntKind, Ty};

pub fn fresh_i64(function: &mut MirFunction) -> MirVReg {
    let id = MirVReg::new(function.vregs.len());
    function.vregs.push(MirVRegInfo {
        ty: Ty::Int(IntKind::I64),
        unique: false,
        disjoint: false,
    });
    id
}

pub fn add_block(function: &mut MirFunction, instrs: Vec<MirInstr>) -> usize {
    let index = function.blocks.len();
    let id = MirBlockId::new(index);
    function.blocks.push(MirBlock {
        instrs,
        terminator: Some(MirTerminator::Goto(id)),
    });
    index
}

pub fn push_instr(function: &mut MirFunction, block: usize, instr: MirInstr) {
    if let Some(target) = function.blocks.get_mut(block) {
        target.instrs.push(instr);
    }
}

pub fn push_goto(function: &mut MirFunction, block: usize, target: usize) {
    if let Some(target_block) = function.blocks.get_mut(block) {
        target_block.terminator = Some(MirTerminator::Goto(MirBlockId::new(target)));
    }
}

pub fn push_branch(
    function: &mut MirFunction,
    block: usize,
    condition: MirVReg,
    yes: usize,
    no: usize,
) {
    if let Some(target_block) = function.blocks.get_mut(block) {
        target_block.terminator = Some(MirTerminator::Branch {
            condition,
            then_block: MirBlockId::new(yes),
            else_block: MirBlockId::new(no),
        });
    }
}

pub fn push_const(function: &mut MirFunction, block: usize, dest: MirVReg, value: i64) {
    push_instr(
        function,
        block,
        MirInstr::Const {
            dest,
            value: MirConst::Int(value.cast_unsigned()),
        },
    );
}

pub fn push_copy(function: &mut MirFunction, block: usize, dest: MirVReg, source: MirVReg) {
    push_instr(function, block, MirInstr::Copy { dest, source });
}

pub fn emit_const(function: &mut MirFunction, block: usize, value: i64) -> MirVReg {
    let dest = fresh_i64(function);
    push_const(function, block, dest, value);
    dest
}

pub fn emit_binary(
    function: &mut MirFunction,
    block: usize,
    op: BinaryOp,
    left: MirVReg,
    right: MirVReg,
) -> MirVReg {
    let dest = fresh_i64(function);
    push_instr(
        function,
        block,
        MirInstr::Binary {
            dest,
            op,
            left,
            right,
        },
    );
    dest
}

pub fn emit_select(
    function: &mut MirFunction,
    block: usize,
    condition: MirVReg,
    then_value: MirVReg,
    else_value: MirVReg,
) -> MirVReg {
    let dest = fresh_i64(function);
    push_instr(
        function,
        block,
        MirInstr::Select {
            dest,
            condition,
            then_value,
            else_value,
        },
    );
    dest
}

pub fn rewrite_header_bound(function: &mut MirFunction, level: &Level, bound: MirVReg) {
    let condition = function
        .blocks
        .get(level.header)
        .and_then(|block| block.terminator.as_ref())
        .and_then(|terminator| match terminator {
            MirTerminator::Branch { condition, .. } => Some(*condition),
            _ => None,
        });
    let Some(condition) = condition else {
        return;
    };
    if let Some(block) = function.blocks.get_mut(level.header) {
        for instr in &mut block.instrs {
            if let MirInstr::Binary {
                dest,
                op: BinaryOp::Less,
                right,
                ..
            } = instr
                && *dest == condition
            {
                *right = bound;
            }
        }
    }
}

pub fn set_header_else(function: &mut MirFunction, level: &Level, target: usize) {
    if let Some(block) = function.blocks.get_mut(level.header)
        && let Some(MirTerminator::Branch { else_block, .. }) = block.terminator.as_mut()
    {
        *else_block = MirBlockId::new(target);
    }
}
