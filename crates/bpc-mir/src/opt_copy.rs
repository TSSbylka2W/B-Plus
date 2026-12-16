use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr, MirTerminator};
use crate::opt::defined_vreg;
use std::collections::HashMap;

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
        MirInstr::Binary { left, right, .. } => {
            fix(left);
            fix(right);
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
