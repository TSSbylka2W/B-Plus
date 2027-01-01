use bpc_mir::{MirBlock, MirInstr, MirProgram, MirTerminator};
use bpc_parser::ast::BinaryOp;

pub const FEATURE_DIM: usize = 16;
const CATEGORIES: usize = 12;

pub fn to_f32(value: usize) -> f32 {
    let capped = value.min(usize::from(u16::MAX));
    f32::from(u16::try_from(capped).unwrap_or(u16::MAX))
}

pub fn scaled(value: usize, full: usize) -> f32 {
    let denom = full.max(1);
    (to_f32(value.min(denom)) / to_f32(denom)).clamp(0.0, 1.0)
}

pub fn successors(block: &MirBlock) -> Vec<usize> {
    match &block.terminator {
        Some(MirTerminator::Goto(target)) => vec![target.index()],
        Some(MirTerminator::Branch {
            then_block,
            else_block,
            ..
        }) => vec![then_block.index(), else_block.index()],
        _ => Vec::new(),
    }
}

pub fn reachability(program: &MirProgram) -> Vec<Vec<Vec<bool>>> {
    let mut per_function = Vec::with_capacity(program.functions.len());
    for function in &program.functions {
        let count = function.blocks.len();
        let mut reach = vec![vec![false; count]; count];
        for (source, block) in function.blocks.iter().enumerate() {
            if let Some(slot) = reach.get_mut(source) {
                if let Some(cell) = slot.get_mut(source) {
                    *cell = true;
                }
                for target in successors(block) {
                    if target < count
                        && let Some(cell) = slot.get_mut(target)
                    {
                        *cell = true;
                    }
                }
            }
        }
        for middle in 0..count {
            for source in 0..count {
                if !reach[source][middle] {
                    continue;
                }
                for target in 0..count {
                    if reach[middle][target] {
                        reach[source][target] = true;
                    }
                }
            }
        }
        per_function.push(reach);
    }
    per_function
}

fn loop_blocks(program: &MirProgram, reaches: &[Vec<Vec<bool>>]) -> (usize, usize, usize) {
    let mut total = 0_usize;
    let mut looped = 0_usize;
    let mut deepest = 0_usize;
    for (function, reach) in program.functions.iter().zip(reaches.iter()) {
        let count = function.blocks.len();
        total = total.saturating_add(count);
        if count == 0 {
            continue;
        }
        let mut edges: Vec<(usize, usize)> = Vec::new();
        for (source, block) in function.blocks.iter().enumerate() {
            for target in successors(block) {
                let back_edge = target < count && target != source && reach[target][source];
                if back_edge {
                    edges.push((source, target));
                }
            }
        }
        for index in 0..count {
            let mut depth = 0_usize;
            for (source, target) in &edges {
                if reach[*target][index] && reach[index][*source] {
                    depth = depth.saturating_add(1);
                }
            }
            if depth > 0 {
                looped = looped.saturating_add(1);
            }
            deepest = deepest.max(depth);
        }
    }
    (total, looped, deepest)
}

fn bump(counts: &mut [usize; CATEGORIES], index: usize) {
    if let Some(cell) = counts.get_mut(index) {
        *cell = cell.saturating_add(1);
    }
}

fn binary_category(op: BinaryOp) -> usize {
    match op {
        BinaryOp::Add | BinaryOp::Subtract => 3,
        BinaryOp::Multiply => 4,
        BinaryOp::Divide | BinaryOp::Remainder => 5,
        BinaryOp::BitAnd
        | BinaryOp::BitOr
        | BinaryOp::BitXor
        | BinaryOp::ShiftLeft
        | BinaryOp::ShiftRight => 6,
        _ => 7,
    }
}

fn scan_instructions(program: &MirProgram) -> [usize; CATEGORIES] {
    let mut counts = [0_usize; CATEGORIES];
    for function in &program.functions {
        for block in &function.blocks {
            if matches!(block.terminator, Some(MirTerminator::Branch { .. })) {
                bump(&mut counts, 11);
            }
            for instr in &block.instrs {
                bump(&mut counts, 0);
                match instr {
                    MirInstr::Const { .. } => bump(&mut counts, 1),
                    MirInstr::Copy { .. } => bump(&mut counts, 2),
                    MirInstr::Binary { op, .. } => {
                        let category = binary_category(*op);
                        bump(&mut counts, category);
                    }
                    MirInstr::MulHigh { .. } => bump(&mut counts, 4),
                    MirInstr::VectorBinary { .. }
                    | MirInstr::VectorCompare { .. }
                    | MirInstr::VectorUnary { .. }
                    | MirInstr::ScanEq { .. }
                    | MirInstr::ShuffleLut { .. }
                    | MirInstr::VectorSimd { .. } => bump(&mut counts, 8),
                    MirInstr::Load { .. }
                    | MirInstr::Store { .. }
                    | MirInstr::LoadBe { .. }
                    | MirInstr::StoreBe { .. }
                    | MirInstr::MemCopy { .. }
                    | MirInstr::Zero { .. }
                    | MirInstr::BoundsCheck { .. }
                    | MirInstr::Prefetch { .. } => bump(&mut counts, 9),
                    MirInstr::Call { .. } => bump(&mut counts, 10),
                    _ => bump(&mut counts, 7),
                }
            }
        }
    }
    counts
}

pub fn extract(program: &MirProgram) -> [f32; FEATURE_DIM] {
    let reaches = reachability(program);
    let (blocks, looped, deepest) = loop_blocks(program, &reaches);
    let counts = scan_instructions(program);
    let instrs = counts[0].max(1);
    [
        scaled(program.functions.len(), 8),
        scaled(blocks, 64),
        scaled(instrs, 512),
        scaled(deepest, 4),
        scaled(looped, blocks),
        scaled(counts[1], instrs),
        scaled(counts[2], instrs),
        scaled(counts[3], instrs),
        scaled(counts[4], instrs),
        scaled(counts[5], instrs),
        scaled(counts[6], instrs),
        scaled(counts[7], instrs),
        scaled(counts[8], instrs),
        scaled(counts[9], instrs),
        scaled(counts[10], instrs),
        scaled(counts[11].saturating_mul(4), blocks),
    ]
}
