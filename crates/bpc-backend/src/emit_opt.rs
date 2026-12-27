use crate::emit::Emitter;
use crate::error::BackendError;
use crate::x64::{AluOp, Cond, Reg};
use bpc_mir::{MirFunction, MirInstr, MirTerminator, MirVReg};
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::Ty;

#[derive(Clone, Copy)]
pub struct BranchPlan {
    pub instr: usize,
    pub op: BinaryOp,
    pub left: MirVReg,
    pub right: MirVReg,
    pub unsigned: bool,
}

pub fn dead_func_addrs(function: &MirFunction) -> Vec<Vec<bool>> {
    let mut uses = vec![0_usize; function.vregs.len()];
    for block in &function.blocks {
        if let Some(terminator) = &block.terminator {
            count_terminator(terminator, &mut uses);
        }
        for instr in &block.instrs {
            count_uses(instr, &mut uses);
        }
    }
    let mut skips = Vec::with_capacity(function.blocks.len());
    for block in &function.blocks {
        let mut row = vec![false; block.instrs.len()];
        for position in 0..block.instrs.len() {
            let MirInstr::Call { callee, .. } = &block.instrs[position] else {
                continue;
            };
            if uses.get(callee.index()).copied().unwrap_or(0) != 1 {
                continue;
            }
            for earlier in (0..position).rev() {
                let instr = &block.instrs[earlier];
                if crate::emit_util::written_dest(instr) != Some(*callee) {
                    continue;
                }
                if matches!(instr, MirInstr::FuncAddr { .. }) {
                    row[earlier] = true;
                }
                break;
            }
        }
        skips.push(row);
    }
    skips
}

pub fn compare_cond(op: BinaryOp) -> Option<Cond> {
    match op {
        BinaryOp::Equal => Some(Cond::Equal),
        BinaryOp::NotEqual => Some(Cond::NotEqual),
        BinaryOp::Less => Some(Cond::Less),
        BinaryOp::LessEqual => Some(Cond::LessEqual),
        BinaryOp::Greater => Some(Cond::Greater),
        BinaryOp::GreaterEqual => Some(Cond::GreaterEqual),
        _ => None,
    }
}

pub fn compare_cond_for(op: BinaryOp, unsigned: bool) -> Option<Cond> {
    if !unsigned {
        return compare_cond(op);
    }
    match op {
        BinaryOp::Equal => Some(Cond::Equal),
        BinaryOp::NotEqual => Some(Cond::NotEqual),
        BinaryOp::Less => Some(Cond::Below),
        BinaryOp::LessEqual => Some(Cond::BelowEqual),
        BinaryOp::Greater => Some(Cond::Above),
        BinaryOp::GreaterEqual => Some(Cond::AboveEqual),
        _ => None,
    }
}

pub fn plan(function: &MirFunction) -> Vec<Option<BranchPlan>> {
    let mut uses = vec![0_usize; function.vregs.len()];
    for block in &function.blocks {
        if let Some(terminator) = &block.terminator {
            count_terminator(terminator, &mut uses);
        }
        for instr in &block.instrs {
            count_uses(instr, &mut uses);
        }
    }
    let mut plans = vec![None; function.blocks.len()];
    for (block_index, block) in function.blocks.iter().enumerate() {
        let Some(MirTerminator::Branch { condition, .. }) = &block.terminator else {
            continue;
        };
        let Some(index) = block.instrs.len().checked_sub(1) else {
            continue;
        };
        let Some(MirInstr::Binary {
            dest,
            op,
            left,
            right,
        }) = block.instrs.get(index)
        else {
            continue;
        };
        if *dest != *condition
            || uses.get(dest.index()).copied().unwrap_or(0) != 1
            || compare_cond(*op).is_none()
        {
            continue;
        }
        let ty = function.vregs.get(left.index()).map(|info| &info.ty);
        if matches!(ty, Some(Ty::F32 | Ty::F64)) {
            continue;
        }
        let unsigned = ty.is_some_and(crate::emit_util::is_unsigned);
        plans[block_index] = Some(BranchPlan {
            instr: index,
            op: *op,
            left: *left,
            right: *right,
            unsigned,
        });
    }
    plans
}

pub fn emit_branch_plan(
    emitter: &mut Emitter<'_>,
    plan: BranchPlan,
    then_label: usize,
    else_label: usize,
    next_label: Option<usize>,
) -> Result<(), BackendError> {
    let cond = compare_cond_for(plan.op, plan.unsigned)
        .ok_or_else(|| BackendError::new("unsupported fused branch comparison"))?;
    let left_direct = emitter.plain_alloc_source(plan.left);
    let left_reg = left_direct.unwrap_or(Reg::Rax);
    if left_direct.is_none() {
        emitter.load(plan.left)?;
    }
    let immediate = emitter
        .plain_const(plan.right)
        .and_then(|value| i32::try_from(value).ok());
    if let Some(short) = immediate {
        if short == 0 && matches!(cond, Cond::Equal | Cond::NotEqual) {
            emitter.asm.test(left_reg, left_reg);
        } else {
            emitter.asm.alu_imm32(AluOp::Compare, left_reg, short);
        }
    } else if let Some(right_reg) = emitter.plain_alloc_source(plan.right) {
        emitter.asm.alu_reg(AluOp::Compare, left_reg, right_reg);
    } else {
        emitter.load_into(plan.right, Reg::Rcx)?;
        emitter.asm.alu_reg(AluOp::Compare, left_reg, Reg::Rcx);
    }
    if next_label == Some(then_label)
        && let Some(inverted) = cond.invert()
    {
        emitter.asm.jump_if(inverted, else_label);
        return Ok(());
    }
    if next_label == Some(else_label) {
        emitter.asm.jump_if(cond, then_label);
        return Ok(());
    }
    emitter.asm.jump_if(cond, then_label);
    emitter.asm.jump(else_label);
    Ok(())
}

fn bump(uses: &mut [usize], reg: MirVReg) {
    if let Some(slot) = uses.get_mut(reg.index()) {
        *slot = slot.saturating_add(1);
    }
}

fn count_terminator(terminator: &MirTerminator, uses: &mut [usize]) {
    match terminator {
        MirTerminator::Branch { condition, .. } => bump(uses, *condition),
        MirTerminator::Return(Some(value)) => bump(uses, *value),
        _ => {}
    }
}

fn count_uses(instr: &MirInstr, uses: &mut [usize]) {
    match instr {
        MirInstr::Copy { source, .. } => bump(uses, *source),
        MirInstr::Binary { left, right, .. }
        | MirInstr::MulHigh { left, right, .. }
        | MirInstr::VectorCompare { left, right, .. } => {
            bump(uses, *left);
            bump(uses, *right);
        }
        MirInstr::Unary { operand, .. } | MirInstr::Cast { operand, .. } => bump(uses, *operand),
        MirInstr::Call {
            callee, args, sret, ..
        } => {
            bump(uses, *callee);
            for arg in args {
                bump(uses, *arg);
            }
            if let Some(value) = sret {
                bump(uses, *value);
            }
        }
        MirInstr::Offset { base, .. } => bump(uses, *base),
        MirInstr::Index { base, index, .. } => {
            bump(uses, *base);
            bump(uses, *index);
        }
        MirInstr::Load { address, .. }
        | MirInstr::LoadBe { address, .. }
        | MirInstr::Zero { address, .. }
        | MirInstr::Prefetch { address, .. } => {
            bump(uses, *address);
        }
        MirInstr::Store { address, value, .. } | MirInstr::StoreBe { address, value, .. } => {
            bump(uses, *address);
            bump(uses, *value);
        }
        MirInstr::MemCopy { dest, source, .. } => {
            bump(uses, *dest);
            bump(uses, *source);
        }
        MirInstr::VectorBinary {
            dest, left, right, ..
        }
        | MirInstr::VectorSimd {
            dest, left, right, ..
        } => {
            bump(uses, *dest);
            bump(uses, *left);
            bump(uses, *right);
        }
        MirInstr::VectorUnary { dest, operand, .. } => {
            bump(uses, *dest);
            bump(uses, *operand);
        }
        MirInstr::ScanEq { source, byte, .. } => {
            bump(uses, *source);
            bump(uses, *byte);
        }
        MirInstr::ShuffleLut {
            dest, data, table, ..
        } => {
            bump(uses, *dest);
            bump(uses, *data);
            bump(uses, *table);
        }
        MirInstr::BoundsCheck { index, length } => {
            bump(uses, *index);
            bump(uses, *length);
        }
        MirInstr::Select {
            condition,
            then_value,
            else_value,
            ..
        } => {
            bump(uses, *condition);
            bump(uses, *then_value);
            bump(uses, *else_value);
        }
        MirInstr::Const { .. }
        | MirInstr::FuncAddr { .. }
        | MirInstr::SlotAddr { .. }
        | MirInstr::GlobalAddr { .. }
        | MirInstr::Opaque { .. }
        | MirInstr::ReadEvent { .. } => {}
    }
}

impl Emitter<'_> {
    pub(super) fn emit_read_event(
        &mut self,
        dest: MirVReg,
        events: &[String],
    ) -> Result<(), BackendError> {
        let (table, count) = self.layout.event_table(self.asm, events);
        self.asm.lea_rip(Reg::R10, table);
        self.asm.mov_imm64(Reg::R11, count);
        let read_event = self.layout.read_event();
        self.asm.call_label(read_event);
        self.store(dest)
    }
}
