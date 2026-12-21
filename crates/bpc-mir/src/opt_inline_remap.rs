use crate::ids::{MirBlockId, MirSlotId, MirVReg};
use crate::ir::{MirBlock, MirFunction, MirInstr, MirTerminator};
use std::collections::HashMap;

pub fn remap_blocks(
    callee: &MirFunction,
    map: &HashMap<MirVReg, MirVReg>,
    base: MirBlockId,
    continuation: MirBlockId,
    dest: Option<MirVReg>,
    slot_base: usize,
) -> Vec<MirBlock> {
    let blocks: Vec<MirBlockId> = (0..callee.blocks.len())
        .map(|index| MirBlockId::new(base.index().saturating_add(index)))
        .collect();
    let mut result = Vec::with_capacity(callee.blocks.len());
    for block in &callee.blocks {
        let mut instrs: Vec<MirInstr> = block
            .instrs
            .iter()
            .map(|instr| remap_instr(instr, map, slot_base))
            .collect();
        let terminator = match &block.terminator {
            Some(MirTerminator::Goto(target)) => {
                blocks.get(target.index()).copied().map(MirTerminator::Goto)
            }
            Some(MirTerminator::Branch {
                condition,
                then_block,
                else_block,
            }) => {
                let then_block = blocks.get(then_block.index()).copied();
                let else_block = blocks.get(else_block.index()).copied();
                match (then_block, else_block) {
                    (Some(then_block), Some(else_block)) => Some(MirTerminator::Branch {
                        condition: remap_vreg(*condition, map),
                        then_block,
                        else_block,
                    }),
                    _ => None,
                }
            }
            Some(MirTerminator::Return(value)) => {
                if let (Some(dest), Some(value)) = (dest, value) {
                    instrs.push(MirInstr::Copy {
                        dest,
                        source: remap_vreg(*value, map),
                    });
                }
                Some(MirTerminator::Goto(continuation))
            }
            Some(MirTerminator::Unreachable) => Some(MirTerminator::Unreachable),
            None => None,
        };
        result.push(MirBlock { instrs, terminator });
    }
    result
}

fn remap_vreg(reg: MirVReg, map: &HashMap<MirVReg, MirVReg>) -> MirVReg {
    map.get(&reg).copied().unwrap_or(reg)
}

fn remap_opt(reg: Option<MirVReg>, map: &HashMap<MirVReg, MirVReg>) -> Option<MirVReg> {
    reg.map(|value| remap_vreg(value, map))
}

fn remap_instr(instr: &MirInstr, map: &HashMap<MirVReg, MirVReg>, slot_base: usize) -> MirInstr {
    match instr {
        MirInstr::Const { dest, value } => MirInstr::Const {
            dest: remap_vreg(*dest, map),
            value: value.clone(),
        },
        MirInstr::Copy { dest, source } => MirInstr::Copy {
            dest: remap_vreg(*dest, map),
            source: remap_vreg(*source, map),
        },
        MirInstr::Binary {
            dest,
            op,
            left,
            right,
        } => MirInstr::Binary {
            dest: remap_vreg(*dest, map),
            op: *op,
            left: remap_vreg(*left, map),
            right: remap_vreg(*right, map),
        },
        MirInstr::Unary { dest, op, operand } => MirInstr::Unary {
            dest: remap_vreg(*dest, map),
            op: *op,
            operand: remap_vreg(*operand, map),
        },
        MirInstr::Cast {
            dest,
            operand,
            target,
        } => MirInstr::Cast {
            dest: remap_vreg(*dest, map),
            operand: remap_vreg(*operand, map),
            target: target.clone(),
        },
        MirInstr::Select {
            dest,
            condition,
            then_value,
            else_value,
        } => MirInstr::Select {
            dest: remap_vreg(*dest, map),
            condition: remap_vreg(*condition, map),
            then_value: remap_vreg(*then_value, map),
            else_value: remap_vreg(*else_value, map),
        },
        MirInstr::Prefetch { address, locality } => MirInstr::Prefetch {
            address: remap_vreg(*address, map),
            locality: *locality,
        },
        MirInstr::FuncAddr { dest, function } => MirInstr::FuncAddr {
            dest: remap_vreg(*dest, map),
            function: *function,
        },
        _ => remap_instr_rest(instr, map, slot_base),
    }
}

fn remap_instr_rest(
    instr: &MirInstr,
    map: &HashMap<MirVReg, MirVReg>,
    slot_base: usize,
) -> MirInstr {
    if let Some(mapped) = remap_vector(instr, map) {
        return mapped;
    }
    match instr {
        MirInstr::Call {
            dest,
            callee,
            args,
            sret,
        } => MirInstr::Call {
            dest: remap_opt(*dest, map),
            callee: remap_vreg(*callee, map),
            args: args.iter().map(|arg| remap_vreg(*arg, map)).collect(),
            sret: remap_opt(*sret, map),
        },
        MirInstr::SlotAddr { dest, slot } => MirInstr::SlotAddr {
            dest: remap_vreg(*dest, map),
            slot: MirSlotId::new(slot.index().saturating_add(slot_base)),
        },
        MirInstr::GlobalAddr { dest, global } => MirInstr::GlobalAddr {
            dest: remap_vreg(*dest, map),
            global: *global,
        },
        MirInstr::Offset { dest, base, bytes } => MirInstr::Offset {
            dest: remap_vreg(*dest, map),
            base: remap_vreg(*base, map),
            bytes: *bytes,
        },
        MirInstr::Index {
            dest,
            base,
            index,
            scale,
        } => MirInstr::Index {
            dest: remap_vreg(*dest, map),
            base: remap_vreg(*base, map),
            index: remap_vreg(*index, map),
            scale: *scale,
        },
        MirInstr::Load { dest, address, ty } => MirInstr::Load {
            dest: remap_vreg(*dest, map),
            address: remap_vreg(*address, map),
            ty: ty.clone(),
        },
        MirInstr::Store { address, value, ty } => MirInstr::Store {
            address: remap_vreg(*address, map),
            value: remap_vreg(*value, map),
            ty: ty.clone(),
        },
        MirInstr::LoadBe {
            dest,
            address,
            kind,
        } => MirInstr::LoadBe {
            dest: remap_vreg(*dest, map),
            address: remap_vreg(*address, map),
            kind: *kind,
        },
        MirInstr::StoreBe {
            address,
            value,
            kind,
        } => MirInstr::StoreBe {
            address: remap_vreg(*address, map),
            value: remap_vreg(*value, map),
            kind: *kind,
        },
        MirInstr::MemCopy {
            dest,
            source,
            bytes,
        } => MirInstr::MemCopy {
            dest: remap_vreg(*dest, map),
            source: remap_vreg(*source, map),
            bytes: *bytes,
        },
        MirInstr::Zero { address, bytes } => MirInstr::Zero {
            address: remap_vreg(*address, map),
            bytes: *bytes,
        },
        MirInstr::BoundsCheck { index, length } => MirInstr::BoundsCheck {
            index: remap_vreg(*index, map),
            length: remap_vreg(*length, map),
        },
        MirInstr::Opaque { dest, name, def } => MirInstr::Opaque {
            dest: remap_vreg(*dest, map),
            name: name.clone(),
            def: *def,
        },
        MirInstr::ReadEvent { dest, events } => MirInstr::ReadEvent {
            dest: remap_vreg(*dest, map),
            events: events.clone(),
        },
        other => other.clone(),
    }
}

fn remap_vector(instr: &MirInstr, map: &HashMap<MirVReg, MirVReg>) -> Option<MirInstr> {
    match instr {
        MirInstr::VectorBinary {
            dest,
            op,
            left,
            right,
            ty,
        } => Some(MirInstr::VectorBinary {
            dest: remap_vreg(*dest, map),
            op: *op,
            left: remap_vreg(*left, map),
            right: remap_vreg(*right, map),
            ty: ty.clone(),
        }),
        MirInstr::VectorUnary {
            dest,
            op,
            operand,
            ty,
        } => Some(MirInstr::VectorUnary {
            dest: remap_vreg(*dest, map),
            op: *op,
            operand: remap_vreg(*operand, map),
            ty: ty.clone(),
        }),
        MirInstr::VectorCompare {
            dest,
            op,
            left,
            right,
            ty,
        } => Some(MirInstr::VectorCompare {
            dest: remap_vreg(*dest, map),
            op: *op,
            left: remap_vreg(*left, map),
            right: remap_vreg(*right, map),
            ty: ty.clone(),
        }),
        MirInstr::ScanEq {
            dest,
            source,
            byte,
            ty,
        } => Some(MirInstr::ScanEq {
            dest: remap_vreg(*dest, map),
            source: remap_vreg(*source, map),
            byte: remap_vreg(*byte, map),
            ty: ty.clone(),
        }),
        MirInstr::ShuffleLut {
            dest,
            data,
            table,
            ty,
        } => Some(MirInstr::ShuffleLut {
            dest: remap_vreg(*dest, map),
            data: remap_vreg(*data, map),
            table: remap_vreg(*table, map),
            ty: ty.clone(),
        }),
        _ => None,
    }
}
