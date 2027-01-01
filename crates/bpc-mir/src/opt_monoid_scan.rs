use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr, MirTerminator};
use crate::opt_monoid_match::{
    goto_target, header_compare, header_end_definition, is_i64, is_increment_by_one,
    monoid_identity,
};
use crate::opt_monoid_rules::{
    body_dest_set, defs_with_positions, position_uses_all, reg_used_in_block_instrs,
    reg_used_in_terminator, supported_body_instr, uses_at, validate_temporaries,
};
use crate::opt_stream_fusion_loops::predecessors;
use crate::opt_stream_fusion_ops::ValueFacts;
use bpc_parser::ast::BinaryOp;

#[derive(Clone, Copy)]
pub struct Accumulator {
    pub reg: MirVReg,
    pub op: BinaryOp,
    pub identity: u64,
}

pub struct MonoidLoop {
    pub header: usize,
    pub preheader: usize,
    pub body: usize,
    pub exit: usize,
    pub index: MirVReg,
    pub compare_op: BinaryOp,
    pub end: MirVReg,
    pub update_index_position: usize,
    pub end_definition: Option<usize>,
    pub inductions: Vec<MirVReg>,
    pub accumulators: Vec<Accumulator>,
}

pub fn find_monoid_loop(function: &MirFunction) -> Option<MonoidLoop> {
    find_monoid_loop_filtered(function, true)
}

pub fn find_monoid_loop_pure(function: &MirFunction) -> Option<MonoidLoop> {
    find_monoid_loop_filtered(function, false)
}

fn find_monoid_loop_filtered(function: &MirFunction, require_memory: bool) -> Option<MonoidLoop> {
    let facts = ValueFacts::build(function);
    let preds = predecessors(function);
    for header in 0..function.blocks.len() {
        if let Some(info) = analyze(function, header, &preds, &facts, require_memory) {
            return Some(info);
        }
    }
    None
}

fn analyze(
    function: &MirFunction,
    header: usize,
    preds: &[Vec<usize>],
    facts: &ValueFacts,
    require_memory: bool,
) -> Option<MonoidLoop> {
    let header_block = function.blocks.get(header)?;
    let MirTerminator::Branch {
        condition,
        then_block,
        else_block,
    } = header_block.terminator.as_ref()?
    else {
        return None;
    };
    let body = then_block.index();
    let exit = else_block.index();
    if body == header || exit == header || body == exit {
        return None;
    }
    let (compare_op, index, end) = header_compare(header_block, *condition)?;
    if !is_i64(function, index) || index == end {
        return None;
    }
    let preheader = find_preheader(preds.get(header)?, header, body, exit)?;
    if !goto_target(function, preheader, header) || !goto_target(function, body, header) {
        return None;
    }
    let body_block = function.blocks.get(body)?;
    if !body_block.instrs.iter().all(supported_body_instr) {
        return None;
    }
    let (loads, stores) = memory_accesses(body_block)?;
    if require_memory {
        if loads == 0 {
            return None;
        }
    } else if loads != 0 || stores != 0 {
        return None;
    }
    let header_defs = defs_with_positions(header_block);
    let end_definition = header_end_definition(header_block, &header_defs, end)?.0;
    let body_defs = body_dest_set(body_block);
    if body_defs.contains_key(&end) {
        return None;
    }
    let defined = defs_with_positions(body_block);
    let index_positions = defined.get(&index)?;
    if index_positions.len() != 1 {
        return None;
    }
    let update_index_position = *index_positions.first()?;
    if !is_increment_by_one(function, body_block, update_index_position, index, facts) {
        return None;
    }
    if uses_at(body_block, index)
        .into_iter()
        .any(|position| position > update_index_position)
    {
        return None;
    }
    let inductions = find_inductions(function, body_block, &defined, index, facts)?;
    let accumulators = find_accumulators(
        function,
        header_block,
        body_block,
        &defined,
        &inductions,
        index,
    )?;
    if accumulators.is_empty() {
        return None;
    }
    validate_temporaries(
        function,
        (header, body),
        (header_block, body_block),
        &defined,
        index,
        &inductions,
        &accumulators,
    )?;
    Some(MonoidLoop {
        header,
        preheader,
        body,
        exit,
        index,
        compare_op,
        end,
        update_index_position,
        end_definition,
        inductions,
        accumulators,
    })
}

fn memory_accesses(block: &crate::ir::MirBlock) -> Option<(usize, usize)> {
    let mut loads = 0usize;
    let mut stores = 0usize;
    for instr in &block.instrs {
        match instr {
            MirInstr::Load { .. } | MirInstr::LoadBe { .. } => loads += 1,
            MirInstr::Store { .. } | MirInstr::StoreBe { .. } => stores += 1,
            MirInstr::Call { .. }
            | MirInstr::MemCopy { .. }
            | MirInstr::Zero { .. }
            | MirInstr::BoundsCheck { .. } => return None,
            _ => {}
        }
    }
    Some((loads, stores))
}

fn find_preheader(
    header_preds: &[usize],
    header: usize,
    body: usize,
    exit: usize,
) -> Option<usize> {
    if header_preds.len() != 2 || !header_preds.contains(&body) {
        return None;
    }
    let preheader = if header_preds.first().copied() == Some(body) {
        *header_preds.get(1)?
    } else {
        *header_preds.first()?
    };
    if preheader == header || preheader == body || preheader == exit {
        return None;
    }
    Some(preheader)
}

fn find_inductions(
    function: &MirFunction,
    body: &crate::ir::MirBlock,
    defined: &std::collections::HashMap<MirVReg, Vec<usize>>,
    index: MirVReg,
    facts: &ValueFacts,
) -> Option<Vec<MirVReg>> {
    let mut inductions = Vec::new();
    for (&reg, positions) in defined {
        if reg == index || positions.len() != 1 {
            continue;
        }
        let position = *positions.first()?;
        if !is_increment_by_one(function, body, position, reg, facts) {
            continue;
        }
        let uses = uses_at(body, reg);
        let counts = position_uses_all(body, position);
        if uses.iter().any(|pos| *pos > position) {
            continue;
        }
        if counts.get(&reg).copied() != Some(1) {
            continue;
        }
        inductions.push(reg);
    }
    inductions.sort_by_key(|reg| reg.index());
    Some(inductions)
}

fn find_accumulators(
    function: &MirFunction,
    header: &crate::ir::MirBlock,
    body: &crate::ir::MirBlock,
    defined: &std::collections::HashMap<MirVReg, Vec<usize>>,
    inductions: &[MirVReg],
    index: MirVReg,
) -> Option<Vec<Accumulator>> {
    let mut accumulators = Vec::new();
    for (&reg, positions) in defined {
        if reg == index || inductions.contains(&reg) || positions.len() != 1 {
            continue;
        }
        if !is_i64(function, reg) {
            continue;
        }
        let position = *positions.first()?;
        let Some(MirInstr::Binary {
            dest,
            op,
            left,
            right,
        }) = body.instrs.get(position)
        else {
            continue;
        };
        if *dest != reg {
            continue;
        }
        let Some(identity) = monoid_identity(*op) else {
            continue;
        };
        let paired = (*left == reg && *right != reg) || (*right == reg && *left != reg);
        if !paired {
            continue;
        }
        let uses = uses_at(body, reg);
        if uses != vec![position] {
            continue;
        }
        if position_uses_all(body, position).get(&reg).copied() != Some(1) {
            continue;
        }
        if reg_used_in_block_instrs(header, reg) || reg_used_in_terminator(header, reg) {
            continue;
        }
        accumulators.push(Accumulator {
            reg,
            op: *op,
            identity,
        });
    }
    accumulators.sort_by_key(|item| item.reg.index());
    Some(accumulators)
}
