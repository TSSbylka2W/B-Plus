use crate::ids::MirVReg;
use crate::ir::{MirBlock, MirFunction, MirInstr, MirTerminator};
use crate::opt::defined_vreg;
use crate::opt_polyhedral_env::Access as EnvAccess;
use crate::opt_polyhedral_env::AffineEnv;
use crate::opt_stream_fusion_ops::collect_uses;
use bpc_parser::ast::{BinaryOp, UnaryOp};
use bpc_typecheck::Ty;
use std::collections::HashSet;

pub struct BodyInfo {
    pub accesses: Vec<EnvAccess>,
    pub defined: HashSet<MirVReg>,
}

pub fn analyze_body(
    function: &MirFunction,
    body_block: usize,
    indices: &HashSet<MirVReg>,
    nest_blocks: &HashSet<usize>,
    env: &AffineEnv,
) -> Option<BodyInfo> {
    let block = function.blocks.get(body_block)?;
    let defined = collect_body_definitions(block, indices)?;
    check_first_uses(block, indices, &defined)?;
    check_body_defined_uses(function, body_block, &defined)?;
    check_index_uses_outside(function, nest_blocks, indices)?;
    let accesses = collect_accesses(block, env)?;
    Some(BodyInfo { accesses, defined })
}

fn collect_body_definitions(
    block: &MirBlock,
    indices: &HashSet<MirVReg>,
) -> Option<HashSet<MirVReg>> {
    let mut defined = HashSet::new();
    for instr in &block.instrs {
        if !allowed_body_instruction(instr) {
            return None;
        }
        if let Some(dest) = defined_vreg(instr) {
            if indices.contains(&dest) {
                return None;
            }
            defined.insert(dest);
        }
    }
    Some(defined)
}

fn allowed_body_instruction(instr: &MirInstr) -> bool {
    match instr {
        MirInstr::Const { .. }
        | MirInstr::Copy { .. }
        | MirInstr::SlotAddr { .. }
        | MirInstr::GlobalAddr { .. }
        | MirInstr::Offset { .. }
        | MirInstr::Index { .. }
        | MirInstr::Load { .. }
        | MirInstr::Store { .. }
        | MirInstr::Select { .. } => true,
        MirInstr::Binary { op, .. } => !matches!(op, BinaryOp::Divide | BinaryOp::Remainder),
        MirInstr::Unary { op, .. } => {
            matches!(op, UnaryOp::Negate | UnaryOp::Not | UnaryOp::BitNot)
        }
        _ => false,
    }
}

fn check_first_uses(
    block: &MirBlock,
    indices: &HashSet<MirVReg>,
    defined: &HashSet<MirVReg>,
) -> Option<()> {
    let mut defined_so_far = HashSet::new();
    for instr in &block.instrs {
        let mut uses = HashSet::new();
        collect_uses(instr, &mut uses);
        for reg in uses {
            if indices.contains(&reg) {
                continue;
            }
            if defined.contains(&reg) && !defined_so_far.contains(&reg) {
                return None;
            }
        }
        if let Some(dest) = defined_vreg(instr) {
            defined_so_far.insert(dest);
        }
    }
    Some(())
}

fn check_body_defined_uses(
    function: &MirFunction,
    body_block: usize,
    defined: &HashSet<MirVReg>,
) -> Option<()> {
    for (index, block) in function.blocks.iter().enumerate() {
        if index == body_block {
            continue;
        }
        let mut uses = block_uses(block);
        uses.extend(terminator_uses(block.terminator.as_ref()));
        if uses.iter().any(|reg| defined.contains(reg)) {
            return None;
        }
    }
    Some(())
}

fn check_index_uses_outside(
    function: &MirFunction,
    nest_blocks: &HashSet<usize>,
    indices: &HashSet<MirVReg>,
) -> Option<()> {
    for (index, block) in function.blocks.iter().enumerate() {
        if nest_blocks.contains(&index) {
            continue;
        }
        let mut uses = block_uses(block);
        uses.extend(terminator_uses(block.terminator.as_ref()));
        if uses.iter().any(|reg| indices.contains(reg)) {
            return None;
        }
    }
    Some(())
}

fn block_uses(block: &MirBlock) -> HashSet<MirVReg> {
    let mut uses = HashSet::new();
    for instr in &block.instrs {
        collect_uses(instr, &mut uses);
    }
    uses
}

fn terminator_uses(terminator: Option<&MirTerminator>) -> HashSet<MirVReg> {
    let mut uses = HashSet::new();
    match terminator {
        Some(MirTerminator::Branch { condition, .. }) => {
            uses.insert(*condition);
        }
        Some(MirTerminator::Return(Some(value))) => {
            uses.insert(*value);
        }
        _ => {}
    }
    uses
}

fn collect_accesses(block: &MirBlock, env: &AffineEnv) -> Option<Vec<EnvAccess>> {
    let mut accesses = Vec::new();
    for instr in &block.instrs {
        let (address, ty, write) = match instr {
            MirInstr::Load { address, ty, .. } => (*address, ty, false),
            MirInstr::Store { address, ty, .. } => (*address, ty, true),
            _ => continue,
        };
        let resolved = env.address(address)?;
        let width = width_of(ty)?;
        accesses.push(EnvAccess {
            root: resolved.root,
            offset: resolved.offset.clone(),
            width,
            write,
        });
    }
    Some(accesses)
}

fn width_of(ty: &Ty) -> Option<i128> {
    let size = ty.scalar_size()?;
    Some(i128::from(size))
}
