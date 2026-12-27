use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr, MirTerminator};
use crate::opt::defined_vreg;
use std::collections::HashMap;

pub fn coalesce_single_def_copies(function: &mut MirFunction) {
    let mut defs = vec![0_u32; function.vregs.len()];
    for param in &function.params {
        bump_def(&mut defs, *param);
    }
    if let Some(sret) = function.sret {
        bump_def(&mut defs, sret);
    }
    for block in &function.blocks {
        for instr in &block.instrs {
            if let Some(dest) = defined_vreg(instr) {
                bump_def(&mut defs, dest);
            }
        }
    }
    let mut replacements: HashMap<MirVReg, MirVReg> = HashMap::new();
    for block in &function.blocks {
        for instr in &block.instrs {
            if let MirInstr::Copy { dest, source } = instr
                && dest != source
                && defs.get(dest.index()).copied() == Some(1)
                && defs.get(source.index()).copied() == Some(1)
            {
                replacements.insert(*dest, *source);
            }
        }
    }
    if replacements.is_empty() {
        return;
    }
    let mut aliases: HashMap<MirVReg, MirVReg> = HashMap::new();
    for dest in replacements.keys() {
        let source = resolve(&replacements, *dest);
        if source != *dest {
            aliases.insert(*dest, source);
        }
    }
    for block in &mut function.blocks {
        block.instrs.retain(
            |instr| !matches!(instr, MirInstr::Copy { dest, .. } if aliases.contains_key(dest)),
        );
        for instr in &mut block.instrs {
            rewrite_uses(instr, &aliases);
        }
        rewrite_terminator(&mut block.terminator, &aliases);
    }
}

fn bump_def(defs: &mut [u32], reg: MirVReg) {
    if let Some(slot) = defs.get_mut(reg.index()) {
        *slot = slot.saturating_add(1);
    }
}

pub fn propagate_copies(function: &mut MirFunction) {
    for block in &mut function.blocks {
        let mut aliases: HashMap<MirVReg, MirVReg> = HashMap::new();
        for instr in &mut block.instrs {
            rewrite_uses(instr, &aliases);
            match instr {
                MirInstr::Copy { dest, source } => {
                    let dest = *dest;
                    let source = resolve(&aliases, *source);
                    forget(&mut aliases, dest);
                    if source != dest {
                        aliases.insert(dest, source);
                    }
                }
                other => {
                    if let Some(dest) = defined_vreg(other) {
                        forget(&mut aliases, dest);
                    }
                }
            }
        }
        rewrite_terminator(&mut block.terminator, &aliases);
    }
}

fn resolve(aliases: &HashMap<MirVReg, MirVReg>, reg: MirVReg) -> MirVReg {
    let mut current = reg;
    for _ in 0..16 {
        let Some(next) = aliases.get(&current).copied() else {
            break;
        };
        if next == current {
            break;
        }
        current = next;
    }
    current
}

fn forget(aliases: &mut HashMap<MirVReg, MirVReg>, reg: MirVReg) {
    aliases.remove(&reg);
    aliases.retain(|_, value| *value != reg);
}

fn rewrite_uses(instr: &mut MirInstr, aliases: &HashMap<MirVReg, MirVReg>) {
    let fix = |reg: &mut MirVReg| {
        *reg = resolve(aliases, *reg);
    };
    match instr {
        MirInstr::Copy { source, .. } => fix(source),
        MirInstr::Binary { left, right, .. }
        | MirInstr::MulHigh { left, right, .. }
        | MirInstr::VectorCompare { left, right, .. } => {
            fix(left);
            fix(right);
        }
        MirInstr::VectorBinary {
            dest, left, right, ..
        }
        | MirInstr::VectorSimd {
            dest, left, right, ..
        } => {
            fix(dest);
            fix(left);
            fix(right);
        }
        MirInstr::VectorUnary { dest, operand, .. } => {
            fix(dest);
            fix(operand);
        }
        MirInstr::ScanEq { source, byte, .. } => {
            fix(source);
            fix(byte);
        }
        MirInstr::ShuffleLut {
            dest, data, table, ..
        } => {
            fix(dest);
            fix(data);
            fix(table);
        }
        MirInstr::Unary { operand, .. } | MirInstr::Cast { operand, .. } => fix(operand),
        MirInstr::Call {
            callee, args, sret, ..
        } => {
            fix(callee);
            for arg in args {
                fix(arg);
            }
            if let Some(value) = sret {
                fix(value);
            }
        }
        MirInstr::Offset { base, .. }
        | MirInstr::Load { address: base, .. }
        | MirInstr::LoadBe { address: base, .. }
        | MirInstr::Zero { address: base, .. } => fix(base),
        MirInstr::Index { base, index, .. } => {
            fix(base);
            fix(index);
        }
        MirInstr::Store { address, value, .. } | MirInstr::StoreBe { address, value, .. } => {
            fix(address);
            fix(value);
        }
        MirInstr::MemCopy { dest, source, .. } => {
            fix(dest);
            fix(source);
        }
        MirInstr::BoundsCheck { index, length } => {
            fix(index);
            fix(length);
        }
        MirInstr::Select {
            condition,
            then_value,
            else_value,
            ..
        } => {
            fix(condition);
            fix(then_value);
            fix(else_value);
        }
        MirInstr::Prefetch { address, .. } => fix(address),
        MirInstr::Const { .. }
        | MirInstr::FuncAddr { .. }
        | MirInstr::SlotAddr { .. }
        | MirInstr::GlobalAddr { .. }
        | MirInstr::Opaque { .. }
        | MirInstr::ReadEvent { .. } => {}
    }
}

fn rewrite_terminator(terminator: &mut Option<MirTerminator>, aliases: &HashMap<MirVReg, MirVReg>) {
    match terminator {
        Some(MirTerminator::Branch { condition, .. }) => {
            *condition = resolve(aliases, *condition);
        }
        Some(MirTerminator::Return(Some(value))) => {
            *value = resolve(aliases, *value);
        }
        _ => {}
    }
}
