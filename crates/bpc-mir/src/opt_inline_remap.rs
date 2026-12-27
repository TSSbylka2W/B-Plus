use crate::ids::{MirBlockId, MirVReg};
use crate::ir::{MirBlock, MirFunction, MirInstr, MirTerminator};
use crate::opt_inline_remap_tail::remap_instr_rest;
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

pub fn remap_vreg(reg: MirVReg, map: &HashMap<MirVReg, MirVReg>) -> MirVReg {
    map.get(&reg).copied().unwrap_or(reg)
}

pub fn remap_opt(reg: Option<MirVReg>, map: &HashMap<MirVReg, MirVReg>) -> Option<MirVReg> {
    reg.map(|value| remap_vreg(value, map))
}

pub fn remap_instr(
    instr: &MirInstr,
    map: &HashMap<MirVReg, MirVReg>,
    slot_base: usize,
) -> MirInstr {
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
        MirInstr::MulHigh { dest, left, right } => MirInstr::MulHigh {
            dest: remap_vreg(*dest, map),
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
