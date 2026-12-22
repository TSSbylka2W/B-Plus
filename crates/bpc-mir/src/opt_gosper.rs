use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr, MirTerminator};
use crate::opt_closed_form::{goto_target, header_loop, loop_latch, pure_body};
use crate::opt_closed_form_body::is_i64;
use crate::opt_gosper_emit::apply;
use crate::opt_gosper_limit::max_safe_count;
use crate::opt_gosper_match::{
    ensure_only_allowed, match_affine_chain, match_affine_direct, match_sum,
};
use crate::opt_stream_fusion_loops::predecessors;
use crate::opt_stream_fusion_ops::{ValueFacts, collect_uses};
use bpc_parser::ast::BinaryOp;
use std::collections::HashSet;

const MAX_ROUNDS: usize = 4;
pub const BOUND: i64 = 1_000_000_000;

pub enum Update {
    Sum {
        term: MirVReg,
        shift: i64,
        ratio: i64,
    },
    Affine {
        ratio: i64,
        add: i64,
    },
}

pub struct Shape {
    pub preheader: usize,
    pub exit: usize,
    pub index: MirVReg,
    pub end: MirVReg,
    pub inclusive: bool,
    pub accum: MirVReg,
    pub subtract: bool,
    pub update: Update,
    pub max_count: i64,
}

impl Shape {
    pub fn guard_reg(&self) -> MirVReg {
        match self.update {
            Update::Sum { term, .. } => term,
            Update::Affine { .. } => self.accum,
        }
    }

    pub fn ignored_regs(&self) -> Vec<MirVReg> {
        let mut ignored = vec![self.index, self.accum];
        if let Update::Sum { term, .. } = self.update {
            ignored.push(term);
        }
        ignored
    }
}

pub fn reduce_gosper(function: &mut MirFunction) {
    for _ in 0..MAX_ROUNDS {
        if !reduce_once(function) {
            break;
        }
        crate::opt_cfg::remove_unreachable(function);
    }
}

fn reduce_once(function: &mut MirFunction) -> bool {
    let facts = ValueFacts::build(function);
    let preds = predecessors(function);
    for header in 0..function.blocks.len() {
        if let Some(shape) = analyze(function, header, &preds, &facts)
            && apply(function, &shape)
        {
            return true;
        }
    }
    false
}

fn analyze(
    function: &MirFunction,
    header: usize,
    preds: &[Vec<usize>],
    facts: &ValueFacts,
) -> Option<Shape> {
    let (inclusive, index, end, body, exit) = header_loop(function, header)?;
    if !is_i64(function, index) || !is_i64(function, end) {
        return None;
    }
    let (latch, loop_blocks) = loop_latch(function, body, header)?;
    let header_preds = preds.get(header)?;
    if header_preds.len() != 2 || !header_preds.contains(&latch) {
        return None;
    }
    let preheader = if header_preds[0] == latch {
        header_preds[1]
    } else {
        header_preds[0]
    };
    if preheader == header || loop_blocks.contains(&preheader) || preheader == exit {
        return None;
    }
    if !goto_target(function, preheader, header) {
        return None;
    }
    let mut instrs = Vec::new();
    for index in &loop_blocks {
        let block = function.blocks.get(*index)?;
        if !pure_body(block) {
            return None;
        }
        instrs.extend(block.instrs.iter());
    }
    let step = scan_step(&instrs, index, facts)?;
    let (update, accum, subtract, mut skip) =
        if let Some((position, dest, subtract, other)) = scan_accumulator(&instrs, index) {
            if !is_i64(function, dest) {
                return None;
            }
            let (update, used) = if let Some((update, used)) =
                match_sum(function, &instrs, position, step, dest, other, facts)
            {
                (update, used)
            } else {
                match_affine_direct(&instrs, position, step, dest, other, facts)?
            };
            (update, dest, subtract, vec![step, position, used])
        } else {
            let (update, dest, used) = match_affine_chain(function, &instrs, facts, step)?;
            let mut skip = vec![step];
            skip.extend(used);
            (update, dest, false, skip)
        };
    skip.sort_unstable();
    skip.dedup();
    ensure_only_allowed(&instrs, &skip)?;
    let shape = Shape {
        preheader,
        exit,
        index,
        end,
        inclusive,
        accum,
        subtract,
        update,
        max_count: 0,
    };
    let shape = Shape {
        max_count: max_safe_count(&shape)?,
        ..shape
    };
    guard_live_out_ignoring(function, &loop_blocks, &shape.ignored_regs(), exit)?;
    Some(shape)
}

fn scan_step(instrs: &[&MirInstr], index: MirVReg, facts: &ValueFacts) -> Option<usize> {
    let mut step = None;
    for (position, instr) in instrs.iter().enumerate() {
        let MirInstr::Binary {
            dest,
            op: BinaryOp::Add,
            left,
            right,
        } = instr
        else {
            continue;
        };
        if *dest != index {
            continue;
        }
        if step.is_some() {
            return None;
        }
        let delta = if *left == index {
            const_i64(facts, *right)?
        } else if *right == index {
            const_i64(facts, *left)?
        } else {
            return None;
        };
        if delta != 1 {
            return None;
        }
        step = Some(position);
    }
    step
}

fn scan_accumulator(
    instrs: &[&MirInstr],
    index: MirVReg,
) -> Option<(usize, MirVReg, bool, MirVReg)> {
    let mut found = None;
    for (position, instr) in instrs.iter().enumerate() {
        let MirInstr::Binary {
            dest,
            op,
            left,
            right,
        } = instr
        else {
            continue;
        };
        if *dest == index || !matches!(op, BinaryOp::Add | BinaryOp::Subtract) {
            continue;
        }
        let other = if *left == *dest && *right != *dest {
            *right
        } else if *op == BinaryOp::Add && *right == *dest && *left != *dest {
            *left
        } else {
            continue;
        };
        if found.is_some() {
            return None;
        }
        found = Some((position, *dest, *op == BinaryOp::Subtract, other));
    }
    found
}

fn const_i64(facts: &ValueFacts, reg: MirVReg) -> Option<i64> {
    Some(facts.constant(reg)?.cast_signed())
}

fn guard_live_out_ignoring(
    function: &MirFunction,
    loop_blocks: &[usize],
    ignored: &[MirVReg],
    exit: usize,
) -> Option<()> {
    let mut defs = HashSet::new();
    for &body in loop_blocks {
        for instr in &function.blocks.get(body)?.instrs {
            if let Some(dest) = crate::opt::defined_vreg(instr) {
                defs.insert(dest);
            }
        }
    }
    for reg in ignored {
        defs.remove(reg);
    }
    if defs.is_empty() {
        return Some(());
    }
    for (block_index, block) in function.blocks.iter().enumerate() {
        if loop_blocks.contains(&block_index) {
            continue;
        }
        let mut uses = HashSet::new();
        for instr in &block.instrs {
            collect_uses(instr, &mut uses);
        }
        match block.terminator.as_ref() {
            Some(MirTerminator::Branch { condition, .. }) => {
                uses.insert(*condition);
            }
            Some(MirTerminator::Return(Some(value))) => {
                uses.insert(*value);
            }
            _ => {}
        }
        if !uses.is_disjoint(&defs) {
            return None;
        }
    }
    if exit >= function.blocks.len() {
        return None;
    }
    Some(())
}
