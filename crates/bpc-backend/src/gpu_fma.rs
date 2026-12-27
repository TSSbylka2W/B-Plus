use bpc_mir::{MirFunction, MirInstr, MirTerminator, MirVReg};
use bpc_typecheck::Ty;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FmaOp {
    pub a: usize,
    pub b: usize,
    pub c: usize,
    pub neg_a: bool,
    pub neg_c: bool,
}

#[derive(Default)]
pub struct FmaPlan {
    fused: HashMap<usize, FmaOp>,
    skip: HashSet<usize>,
}

impl FmaPlan {
    pub fn build(function: &MirFunction) -> Self {
        let mut uses = vec![0_u32; function.vregs.len()];
        for block in &function.blocks {
            for instr in &block.instrs {
                let mut list = Vec::new();
                collect_uses(instr, &mut list);
                for reg in list {
                    if let Some(slot) = uses.get_mut(reg.index()) {
                        *slot = slot.saturating_add(1);
                    }
                }
            }
            if let Some(MirTerminator::Branch { condition, .. }) = &block.terminator
                && let Some(slot) = uses.get_mut(condition.index())
            {
                *slot = slot.saturating_add(1);
            }
            if let Some(MirTerminator::Return(Some(value))) = &block.terminator
                && let Some(slot) = uses.get_mut(value.index())
            {
                *slot = slot.saturating_add(1);
            }
        }
        let mut muls: HashMap<usize, (usize, usize)> = HashMap::new();
        for block in &function.blocks {
            for instr in &block.instrs {
                if let MirInstr::Binary {
                    dest,
                    op: bpc_parser::ast::BinaryOp::Multiply,
                    left,
                    right,
                } = instr
                {
                    let is_f32 = function
                        .vregs
                        .get(dest.index())
                        .is_some_and(|info| matches!(info.ty, Ty::F32));
                    if is_f32 && uses.get(dest.index()) == Some(&1) {
                        muls.insert(dest.index(), (left.index(), right.index()));
                    }
                }
            }
        }
        let mut fused = HashMap::new();
        let mut skip = HashSet::new();
        for block in &function.blocks {
            for instr in &block.instrs {
                let MirInstr::Binary {
                    dest,
                    op: op @ (bpc_parser::ast::BinaryOp::Add | bpc_parser::ast::BinaryOp::Subtract),
                    left,
                    right,
                } = instr
                else {
                    continue;
                };
                let is_f32 = function
                    .vregs
                    .get(dest.index())
                    .is_some_and(|info| matches!(info.ty, Ty::F32));
                if !is_f32 {
                    continue;
                }
                let subtract = matches!(op, bpc_parser::ast::BinaryOp::Subtract);
                let candidate = if let Some((a, b)) = muls.get(&left.index()) {
                    Some(FmaOp {
                        a: *a,
                        b: *b,
                        c: right.index(),
                        neg_a: false,
                        neg_c: subtract,
                    })
                } else {
                    muls.get(&right.index()).map(|(a, b)| FmaOp {
                        a: *a,
                        b: *b,
                        c: left.index(),
                        neg_a: subtract,
                        neg_c: false,
                    })
                };
                let Some(plan) = candidate else {
                    continue;
                };
                let mul_reg = if muls.contains_key(&left.index()) {
                    left.index()
                } else {
                    right.index()
                };
                skip.insert(mul_reg);
                fused.insert(dest.index(), plan);
            }
        }
        Self { fused, skip }
    }

    pub fn op(&self, dest: MirVReg) -> Option<FmaOp> {
        self.fused.get(&dest.index()).copied()
    }

    pub fn should_skip(&self, instr: &MirInstr) -> bool {
        match instr {
            MirInstr::Binary {
                dest,
                op: bpc_parser::ast::BinaryOp::Multiply,
                ..
            } => self.skip.contains(&dest.index()),
            _ => false,
        }
    }
}

fn collect_uses(instr: &MirInstr, uses: &mut Vec<MirVReg>) {
    match instr {
        MirInstr::Const { .. }
        | MirInstr::FuncAddr { .. }
        | MirInstr::SlotAddr { .. }
        | MirInstr::GlobalAddr { .. }
        | MirInstr::Opaque { .. }
        | MirInstr::ReadEvent { .. } => {}
        MirInstr::Copy { source, .. }
        | MirInstr::Unary {
            operand: source, ..
        }
        | MirInstr::Cast {
            operand: source, ..
        } => uses.push(*source),
        MirInstr::VectorUnary { operand, .. } => uses.push(*operand),
        MirInstr::VectorBinary { left, right, .. }
        | MirInstr::VectorCompare { left, right, .. }
        | MirInstr::VectorSimd { left, right, .. }
        | MirInstr::Binary { left, right, .. }
        | MirInstr::MulHigh { left, right, .. } => {
            uses.push(*left);
            uses.push(*right);
        }
        MirInstr::ScanEq { source, byte, .. } => {
            uses.push(*source);
            uses.push(*byte);
        }
        MirInstr::ShuffleLut { data, table, .. } => {
            uses.push(*data);
            uses.push(*table);
        }
        MirInstr::Select {
            condition,
            then_value,
            else_value,
            ..
        } => {
            uses.push(*condition);
            uses.push(*then_value);
            uses.push(*else_value);
        }
        MirInstr::Offset { base, .. } => uses.push(*base),
        MirInstr::Call {
            callee, args, sret, ..
        } => {
            uses.push(*callee);
            uses.extend(args.iter().copied());
            if let Some(sret) = sret {
                uses.push(*sret);
            }
        }
        MirInstr::Index { base, index, .. } => {
            uses.push(*base);
            uses.push(*index);
        }
        MirInstr::Load { address, .. }
        | MirInstr::LoadBe { address, .. }
        | MirInstr::Zero { address, .. }
        | MirInstr::Prefetch { address, .. } => uses.push(*address),
        MirInstr::Store { address, value, .. } | MirInstr::StoreBe { address, value, .. } => {
            uses.push(*address);
            uses.push(*value);
        }
        MirInstr::MemCopy { dest, source, .. } => {
            uses.push(*dest);
            uses.push(*source);
        }
        MirInstr::BoundsCheck { index, length } => {
            uses.push(*index);
            uses.push(*length);
        }
    }
}
