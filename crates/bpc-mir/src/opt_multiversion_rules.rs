use crate::ids::MirVReg;
use crate::ir::{MirConst, MirFunction, MirInstr};
use crate::opt_inline::resolve_functions;
use crate::opt_stream_fusion_ops::{ValueFacts, collect_uses, instr_dest};
use bpc_hir::{BuiltinFunction, FunctionId};
use bpc_parser::ast::BinaryOp;
use std::collections::{HashMap, HashSet};

pub const MAX_BODY_INSTRS: usize = 24;

fn def_positions(instrs: &[MirInstr], reg: MirVReg) -> Vec<usize> {
    instrs
        .iter()
        .enumerate()
        .filter_map(|(pos, instr)| (instr_dest(instr) == Some(reg)).then_some(pos))
        .collect()
}

fn unique_def(instrs: &[MirInstr], reg: MirVReg) -> Result<usize, &'static str> {
    let defs = def_positions(instrs, reg);
    match defs.as_slice() {
        [pos] => Ok(*pos),
        _ => Err("index_update"),
    }
}

fn is_one(reg: MirVReg, instrs: &[MirInstr], facts: &ValueFacts) -> bool {
    if facts.constant(reg) == Some(1) {
        return true;
    }
    instrs.iter().any(|instr| {
        matches!(
            instr,
            MirInstr::Const {
                dest,
                value: MirConst::Int(value),
            } if *dest == reg && *value == 1
        )
    })
}

fn instr_uses(instr: &MirInstr, reg: MirVReg) -> bool {
    let mut used = HashSet::new();
    collect_uses(instr, &mut used);
    used.contains(&reg)
}

pub fn index_update_chain(
    instrs: &[MirInstr],
    index: MirVReg,
    facts: &ValueFacts,
) -> Result<HashSet<usize>, &'static str> {
    let def_pos = unique_def(instrs, index)?;
    let mut marked = HashSet::new();
    let mut current_pos = def_pos;
    let mut current_reg = index;
    for _ in 0..8 {
        let instr = instrs.get(current_pos).ok_or("index_update")?;
        if instr_dest(instr) != Some(current_reg) {
            return Err("index_update");
        }
        marked.insert(current_pos);
        match instr {
            MirInstr::Binary {
                op: BinaryOp::Add,
                left,
                right,
                ..
            } => {
                let step = if *left == index && *right != index {
                    *right
                } else if *right == index && *left != index {
                    *left
                } else {
                    return Err("index_update");
                };
                if !is_one(step, instrs, facts) {
                    return Err("index_update");
                }
                validate_chain_uses(instrs, &marked, def_pos, index)?;
                return Ok(marked);
            }
            MirInstr::Copy { source, .. } => {
                let next = unique_def(instrs, *source)?;
                if next >= current_pos {
                    return Err("index_update");
                }
                current_reg = *source;
                current_pos = next;
            }
            _ => return Err("index_update"),
        }
    }
    Err("index_update")
}

fn validate_chain_uses(
    instrs: &[MirInstr],
    marked: &HashSet<usize>,
    def_pos: usize,
    index: MirVReg,
) -> Result<(), &'static str> {
    let mut marked_dests = HashSet::new();
    for &pos in marked {
        if let Some(dest) = instrs.get(pos).and_then(instr_dest)
            && dest != index
        {
            marked_dests.insert(dest);
        }
    }
    for (pos, instr) in instrs.iter().enumerate() {
        if pos > def_pos && instr_uses(instr, index) {
            return Err("index_update");
        }
        if marked.contains(&pos) {
            continue;
        }
        let mut used = HashSet::new();
        collect_uses(instr, &mut used);
        if used.iter().any(|reg| marked_dests.contains(reg)) {
            return Err("index_update");
        }
    }
    Ok(())
}

pub fn validate_latch(
    function: &MirFunction,
    latch: usize,
    index: MirVReg,
    facts: &ValueFacts,
) -> Result<(), &'static str> {
    let block = function.blocks.get(latch).ok_or("shape")?;
    let chain = index_update_chain(&block.instrs, index, facts)?;
    if chain.len() != block.instrs.len() {
        return Err("index_update");
    }
    Ok(())
}

pub fn validate_body(instrs: &[MirInstr], skip: &HashSet<usize>) -> Result<(), &'static str> {
    if instrs.is_empty() {
        return Err("shape");
    }
    if instrs.len() > MAX_BODY_INSTRS {
        return Err("too_large");
    }
    for (pos, instr) in instrs.iter().enumerate() {
        if skip.contains(&pos) {
            continue;
        }
        match instr {
            MirInstr::Const { .. }
            | MirInstr::Copy { .. }
            | MirInstr::Binary { .. }
            | MirInstr::Unary { .. }
            | MirInstr::Cast { .. }
            | MirInstr::SlotAddr { .. }
            | MirInstr::GlobalAddr { .. }
            | MirInstr::Offset { .. }
            | MirInstr::Index { .. }
            | MirInstr::Load { .. }
            | MirInstr::Store { .. }
            | MirInstr::LoadBe { .. }
            | MirInstr::StoreBe { .. }
            | MirInstr::MemCopy { .. }
            | MirInstr::Zero { .. }
            | MirInstr::BoundsCheck { .. }
            | MirInstr::Select { .. } => {}
            MirInstr::Call { .. } => return Err("Call"),
            _ => return Err("unsupported_body"),
        }
    }
    Ok(())
}

pub fn validate_header_setup(
    function: &MirFunction,
    instrs: &[MirInstr],
    compare_pos: usize,
    condition: MirVReg,
    index: MirVReg,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
) -> Result<Vec<MirInstr>, &'static str> {
    let resolved = resolve_functions(function);
    let mut setup = Vec::new();
    for (pos, instr) in instrs.iter().enumerate() {
        if pos == compare_pos {
            continue;
        }
        if let Some(dest) = instr_dest(instr)
            && (dest == index || dest == condition)
        {
            return Err("header_varying");
        }
        if instr_uses(instr, index) || instr_uses(instr, condition) {
            return Err("header_varying");
        }
        if !allowed_setup(instr, &resolved, builtins) {
            return Err(if matches!(instr, MirInstr::Call { .. }) {
                "Call"
            } else {
                "header_unsupported"
            });
        }
        setup.push(instr.clone());
    }
    Ok(setup)
}

fn allowed_setup(
    instr: &MirInstr,
    resolved: &HashMap<MirVReg, FunctionId>,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
) -> bool {
    match instr {
        MirInstr::Call {
            callee, args, sret, ..
        } => {
            if sret.is_some() || args.len() > 4 {
                return false;
            }
            let Some(id) = resolved.get(callee).copied() else {
                return false;
            };
            matches!(
                builtins.get(&id).copied(),
                Some(
                    BuiltinFunction::Len
                        | BuiltinFunction::Strlen
                        | BuiltinFunction::AbsI64
                        | BuiltinFunction::CtzI64
                        | BuiltinFunction::MinI64
                        | BuiltinFunction::MaxI64
                )
            )
        }
        MirInstr::Const { .. }
        | MirInstr::Copy { .. }
        | MirInstr::Binary { .. }
        | MirInstr::Unary { .. }
        | MirInstr::Cast { .. }
        | MirInstr::FuncAddr { .. }
        | MirInstr::SlotAddr { .. }
        | MirInstr::GlobalAddr { .. }
        | MirInstr::Offset { .. }
        | MirInstr::Index { .. }
        | MirInstr::Load { .. }
        | MirInstr::LoadBe { .. }
        | MirInstr::MemCopy { .. }
        | MirInstr::Select { .. } => true,
        _ => false,
    }
}
