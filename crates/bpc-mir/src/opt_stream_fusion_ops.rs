use crate::ids::MirVReg;
use crate::ir::{MirConst, MirFunction, MirInstr};
use bpc_parser::ast::{BinaryOp, UnaryOp};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ValueKey {
    Const(u64),
    Reg(MirVReg),
}

pub struct ValueFacts {
    consts: HashMap<MirVReg, u64>,
    copies: HashMap<MirVReg, MirVReg>,
}

impl ValueFacts {
    pub fn build(function: &MirFunction) -> Self {
        let mut defs: HashMap<MirVReg, usize> = HashMap::new();
        for block in &function.blocks {
            for instr in &block.instrs {
                if let Some(dest) = instr_dest(instr) {
                    *defs.entry(dest).or_insert(0) += 1;
                }
            }
        }
        let mut consts = HashMap::new();
        let mut copies = HashMap::new();
        for block in &function.blocks {
            for instr in &block.instrs {
                let single =
                    instr_dest(instr).is_some_and(|dest| defs.get(&dest).copied() == Some(1));
                if !single {
                    continue;
                }
                match instr {
                    MirInstr::Const {
                        dest,
                        value: MirConst::Int(value),
                    } => {
                        consts.insert(*dest, *value);
                    }
                    MirInstr::Copy { dest, source } => {
                        copies.insert(*dest, *source);
                    }
                    _ => {}
                }
            }
        }
        Self { consts, copies }
    }

    pub fn constant(&self, reg: MirVReg) -> Option<u64> {
        let mut current = reg;
        for _ in 0..16 {
            if let Some(value) = self.consts.get(&current) {
                return Some(*value);
            }
            match self.copies.get(&current) {
                Some(next) if *next != current => current = *next,
                _ => return None,
            }
        }
        None
    }

    pub fn key(&self, reg: MirVReg) -> ValueKey {
        if let Some(value) = self.constant(reg) {
            return ValueKey::Const(value);
        }
        let mut current = reg;
        for _ in 0..16 {
            match self.copies.get(&current) {
                Some(next) if *next != current => current = *next,
                _ => break,
            }
        }
        ValueKey::Reg(current)
    }
}

pub fn instr_dest(instr: &MirInstr) -> Option<MirVReg> {
    match instr {
        MirInstr::Const { dest, .. }
        | MirInstr::Copy { dest, .. }
        | MirInstr::Binary { dest, .. }
        | MirInstr::MulHigh { dest, .. }
        | MirInstr::VectorBinary { dest, .. }
        | MirInstr::VectorSimd { dest, .. }
        | MirInstr::VectorUnary { dest, .. }
        | MirInstr::VectorCompare { dest, .. }
        | MirInstr::Unary { dest, .. }
        | MirInstr::Cast { dest, .. }
        | MirInstr::FuncAddr { dest, .. }
        | MirInstr::SlotAddr { dest, .. }
        | MirInstr::GlobalAddr { dest, .. }
        | MirInstr::Offset { dest, .. }
        | MirInstr::Index { dest, .. }
        | MirInstr::Load { dest, .. }
        | MirInstr::LoadBe { dest, .. }
        | MirInstr::Opaque { dest, .. }
        | MirInstr::ReadEvent { dest, .. }
        | MirInstr::ScanEq { dest, .. }
        | MirInstr::Select { dest, .. } => Some(*dest),
        MirInstr::Call { dest, .. } => *dest,
        MirInstr::Store { .. }
        | MirInstr::StoreBe { .. }
        | MirInstr::MemCopy { .. }
        | MirInstr::ShuffleLut { .. }
        | MirInstr::Zero { .. }
        | MirInstr::BoundsCheck { .. }
        | MirInstr::Prefetch { .. } => None,
    }
}

pub fn collect_uses(instr: &MirInstr, out: &mut HashSet<MirVReg>) {
    match instr {
        MirInstr::Copy { source, .. } => insert(out, *source),
        MirInstr::Binary { left, right, .. }
        | MirInstr::MulHigh { left, right, .. }
        | MirInstr::VectorBinary { left, right, .. }
        | MirInstr::VectorSimd { left, right, .. }
        | MirInstr::VectorCompare { left, right, .. } => {
            insert(out, *left);
            insert(out, *right);
        }
        MirInstr::VectorUnary { operand, .. }
        | MirInstr::Unary { operand, .. }
        | MirInstr::Cast { operand, .. } => insert(out, *operand),
        MirInstr::Call {
            callee, args, sret, ..
        } => {
            insert(out, *callee);
            for arg in args {
                insert(out, *arg);
            }
            if let Some(sret) = sret {
                insert(out, *sret);
            }
        }
        MirInstr::Offset { base, .. } => insert(out, *base),
        MirInstr::Index { base, index, .. } => {
            insert(out, *base);
            insert(out, *index);
        }
        MirInstr::BoundsCheck { index, length } => {
            insert(out, *index);
            insert(out, *length);
        }
        MirInstr::ScanEq { source, byte, .. } => {
            insert(out, *source);
            insert(out, *byte);
        }
        MirInstr::ShuffleLut {
            dest, data, table, ..
        } => {
            insert(out, *dest);
            insert(out, *data);
            insert(out, *table);
        }
        MirInstr::Load { address, .. }
        | MirInstr::LoadBe { address, .. }
        | MirInstr::Zero { address, .. }
        | MirInstr::Prefetch { address, .. } => insert(out, *address),
        MirInstr::Store { address, value, .. } | MirInstr::StoreBe { address, value, .. } => {
            insert(out, *address);
            insert(out, *value);
        }
        MirInstr::MemCopy { dest, source, .. } => {
            insert(out, *dest);
            insert(out, *source);
        }
        MirInstr::Select {
            condition,
            then_value,
            else_value,
            ..
        } => {
            insert(out, *condition);
            insert(out, *then_value);
            insert(out, *else_value);
        }
        _ => {}
    }
}

fn insert(out: &mut HashSet<MirVReg>, reg: MirVReg) {
    out.insert(reg);
}

pub fn collect_defs(instr: &MirInstr, out: &mut HashSet<MirVReg>) {
    if let Some(dest) = instr_dest(instr) {
        out.insert(dest);
    }
}

pub fn movable_setup(instr: &MirInstr, facts: &ValueFacts) -> bool {
    match instr {
        MirInstr::Const { .. }
        | MirInstr::Copy { .. }
        | MirInstr::Cast { .. }
        | MirInstr::FuncAddr { .. }
        | MirInstr::SlotAddr { .. }
        | MirInstr::GlobalAddr { .. }
        | MirInstr::Offset { .. }
        | MirInstr::Index { .. }
        | MirInstr::Select { .. } => true,
        MirInstr::Unary { op, .. } => !matches!(op, UnaryOp::Dereference),
        MirInstr::Binary { op, right, .. } => match op {
            BinaryOp::Divide | BinaryOp::Remainder => facts
                .constant(*right)
                .is_some_and(|value| value != 0 && value != u64::MAX),
            _ => true,
        },
        _ => false,
    }
}

pub fn rewrite_operands(instr: &mut MirInstr, from: MirVReg, to: MirVReg) {
    let swap = |reg: &mut MirVReg| {
        if *reg == from {
            *reg = to;
        }
    };
    match instr {
        MirInstr::Copy { source, .. } => swap(source),
        MirInstr::Binary { left, right, .. }
        | MirInstr::MulHigh { left, right, .. }
        | MirInstr::VectorBinary { left, right, .. }
        | MirInstr::VectorSimd { left, right, .. }
        | MirInstr::VectorCompare { left, right, .. } => {
            swap(left);
            swap(right);
        }
        MirInstr::VectorUnary { operand, .. }
        | MirInstr::Unary { operand, .. }
        | MirInstr::Cast { operand, .. } => swap(operand),
        MirInstr::ScanEq { source, byte, .. } => {
            swap(source);
            swap(byte);
        }
        MirInstr::ShuffleLut {
            dest, data, table, ..
        } => {
            swap(dest);
            swap(data);
            swap(table);
        }
        MirInstr::Call {
            callee, args, sret, ..
        } => {
            swap(callee);
            for arg in args {
                swap(arg);
            }
            if let Some(sret) = sret {
                swap(sret);
            }
        }
        MirInstr::Offset { base, .. } => swap(base),
        MirInstr::Index { base, index, .. } => {
            swap(base);
            swap(index);
        }
        MirInstr::Load { address, .. }
        | MirInstr::LoadBe { address, .. }
        | MirInstr::Zero { address, .. }
        | MirInstr::Prefetch { address, .. } => swap(address),
        MirInstr::Store { address, value, .. } | MirInstr::StoreBe { address, value, .. } => {
            swap(address);
            swap(value);
        }
        MirInstr::MemCopy { dest, source, .. } => {
            swap(dest);
            swap(source);
        }
        MirInstr::BoundsCheck { index, length } => {
            swap(index);
            swap(length);
        }
        MirInstr::Select {
            condition,
            then_value,
            else_value,
            ..
        } => {
            swap(condition);
            swap(then_value);
            swap(else_value);
        }
        MirInstr::Const { .. }
        | MirInstr::FuncAddr { .. }
        | MirInstr::SlotAddr { .. }
        | MirInstr::GlobalAddr { .. }
        | MirInstr::Opaque { .. }
        | MirInstr::ReadEvent { .. } => {}
    }
}
