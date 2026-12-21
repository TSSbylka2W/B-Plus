use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr};
use crate::opt_inline::resolve_functions;
use crate::opt_memory_pack_addr::{single_consts, terminator_uses};
use crate::opt_string_cfg::instr_uses;
use bpc_hir::{BuiltinFunction, FunctionId};
use bpc_parser::ast::BinaryOp;
use std::collections::HashMap;

pub const MAX_ALLOC_SIZE: i64 = 4096;
pub const MAX_ADDED_FRAME: u64 = 8192;
pub const MAX_PROMOTIONS: usize = 16;

pub struct Candidate {
    pub block: usize,
    pub position: usize,
    pub pointer: MirVReg,
    pub size: u64,
}

fn definition_counts(function: &MirFunction) -> Vec<u32> {
    let mut counts = vec![0_u32; function.vregs.len()];
    for param in &function.params {
        if let Some(entry) = counts.get_mut(param.index()) {
            *entry = entry.saturating_add(1);
        }
    }
    for block in &function.blocks {
        for instr in &block.instrs {
            if let Some(dest) = crate::opt::defined_vreg(instr)
                && let Some(entry) = counts.get_mut(dest.index())
            {
                *entry = entry.saturating_add(1);
            }
        }
    }
    counts
}

fn use_counts(function: &MirFunction) -> Vec<u32> {
    let mut counts = vec![0_u32; function.vregs.len()];
    let mut bump = |reg: MirVReg| {
        if let Some(entry) = counts.get_mut(reg.index()) {
            *entry = entry.saturating_add(1);
        }
    };
    for block in &function.blocks {
        for instr in &block.instrs {
            for reg in instr_uses(instr) {
                bump(reg);
            }
        }
        for reg in terminator_uses(block.terminator.as_ref()) {
            bump(reg);
        }
    }
    counts
}

fn frame_bytes(function: &MirFunction) -> u64 {
    function.slots.iter().fold(0_u64, |total, slot| {
        total.saturating_add(u64::from(slot.bytes))
    })
}

fn allowed_memory_arg(kind: Option<BuiltinFunction>, count: usize, index: usize) -> bool {
    match kind {
        Some(BuiltinFunction::MemFree) => count == 1 && index == 0,
        Some(
            BuiltinFunction::MemReadU8
            | BuiltinFunction::MemReadI64
            | BuiltinFunction::MemWriteU8
            | BuiltinFunction::MemWriteI64
            | BuiltinFunction::MemSet,
        ) => index == 0,
        Some(BuiltinFunction::MemCopy) => index == 0 || index == 1,
        _ => false,
    }
}

struct Scan<'a> {
    function: &'a MirFunction,
    pointer: MirVReg,
    resolved: &'a HashMap<MirVReg, FunctionId>,
    builtins: &'a HashMap<FunctionId, BuiltinFunction>,
    consts: &'a HashMap<MirVReg, i64>,
    uses: &'a [u32],
    candidate_block: usize,
    candidate_position: usize,
}

impl Scan<'_> {
    fn call(&self, block: usize, position: usize, instr: &MirInstr) -> bool {
        let MirInstr::Call {
            dest,
            callee,
            args,
            sret,
        } = instr
        else {
            return false;
        };
        if *dest == Some(self.pointer) || *callee == self.pointer || *sret == Some(self.pointer) {
            return false;
        }
        let kind = self
            .resolved
            .get(callee)
            .and_then(|id| self.builtins.get(id).copied());
        let mut uses_pointer = false;
        for (index, arg) in args.iter().enumerate() {
            if *arg != self.pointer {
                continue;
            }
            uses_pointer = true;
            if !allowed_memory_arg(kind, args.len(), index) {
                return false;
            }
        }
        if !uses_pointer {
            return true;
        }
        if kind != Some(BuiltinFunction::MemFree) {
            return true;
        }
        if let Some(dest) = dest
            && self.uses.get(dest.index()).copied().unwrap_or(0) != 0
        {
            return false;
        }
        block != self.candidate_block || position != self.candidate_position
    }

    fn binary(&self, instr: &MirInstr) -> bool {
        let MirInstr::Binary {
            op, left, right, ..
        } = instr
        else {
            return false;
        };
        if *left != self.pointer && *right != self.pointer {
            return true;
        }
        if !matches!(op, BinaryOp::Equal | BinaryOp::NotEqual) {
            return false;
        }
        let other = if *left == self.pointer { *right } else { *left };
        self.consts.get(&other).copied() == Some(0)
    }

    fn check(&self) -> bool {
        for (block_index, block) in self.function.blocks.iter().enumerate() {
            for (position, instr) in block.instrs.iter().enumerate() {
                if block_index == self.candidate_block && position == self.candidate_position {
                    continue;
                }
                if matches!(instr, MirInstr::Call { .. }) {
                    if !self.call(block_index, position, instr) {
                        return false;
                    }
                    continue;
                }
                if matches!(instr, MirInstr::Binary { .. }) {
                    if !self.binary(instr) {
                        return false;
                    }
                    continue;
                }
                if crate::opt::defined_vreg(instr) == Some(self.pointer)
                    || instr_uses(instr).contains(&self.pointer)
                {
                    return false;
                }
            }
            if terminator_uses(block.terminator.as_ref()).contains(&self.pointer) {
                return false;
            }
        }
        true
    }
}

pub fn find_candidate(
    function: &MirFunction,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
) -> Option<Candidate> {
    let resolved = resolve_functions(function);
    let consts = single_consts(function);
    let defs = definition_counts(function);
    let uses = use_counts(function);
    let base_frame = frame_bytes(function);
    for (block_index, block) in function.blocks.iter().enumerate() {
        for (position, instr) in block.instrs.iter().enumerate() {
            let MirInstr::Call {
                dest: Some(pointer),
                callee,
                args,
                sret: None,
            } = instr
            else {
                continue;
            };
            if args.len() != 1 || defs.get(pointer.index()).copied() != Some(1) {
                continue;
            }
            let Some(kind) = resolved
                .get(callee)
                .and_then(|id| builtins.get(id).copied())
            else {
                continue;
            };
            if !matches!(
                kind,
                BuiltinFunction::MemAlloc | BuiltinFunction::MemAllocZeroed
            ) {
                continue;
            }
            let Some(size) = consts.get(&args[0]).copied() else {
                continue;
            };
            if !(1..=MAX_ALLOC_SIZE).contains(&size) {
                continue;
            }
            let size = u64::try_from(size).ok()?;
            if base_frame.saturating_add(size) > MAX_ADDED_FRAME {
                continue;
            }
            let scan = Scan {
                function,
                pointer: *pointer,
                resolved: &resolved,
                builtins,
                consts: &consts,
                uses: &uses,
                candidate_block: block_index,
                candidate_position: position,
            };
            if scan.check() {
                return Some(Candidate {
                    block: block_index,
                    position,
                    pointer: *pointer,
                    size,
                });
            }
        }
    }
    None
}
