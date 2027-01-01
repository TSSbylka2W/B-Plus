use bpc_mir::{MirFunction, MirInstr, MirProgram, MirTerminator};
use bpc_parser::ast::BinaryOp;

const SCALAR_SCALE: u64 = 8;

fn binary_cost(op: BinaryOp) -> u64 {
    match op {
        BinaryOp::Multiply => 3,
        BinaryOp::Divide | BinaryOp::Remainder => 12,
        _ => 1,
    }
}

fn scalar_cost(instr: &MirInstr) -> u64 {
    match instr {
        MirInstr::Const { .. }
        | MirInstr::Copy { .. }
        | MirInstr::VectorBinary { .. }
        | MirInstr::VectorSimd { .. } => 1,
        MirInstr::Binary { op, .. } => binary_cost(*op),
        _ => 2,
    }
}

fn vector_like(instr: &MirInstr) -> bool {
    matches!(
        instr,
        MirInstr::VectorBinary { .. } | MirInstr::VectorSimd { .. }
    )
}

fn weighted_cost(instr: &MirInstr) -> u64 {
    let base = scalar_cost(instr);
    if vector_like(instr) {
        return base;
    }
    base.saturating_mul(SCALAR_SCALE)
}

fn terminator_successors(terminator: &MirTerminator) -> Vec<usize> {
    match terminator {
        MirTerminator::Goto(target) => vec![target.index()],
        MirTerminator::Branch {
            then_block,
            else_block,
            ..
        } => vec![then_block.index(), else_block.index()],
        MirTerminator::Return(_) | MirTerminator::Unreachable => Vec::new(),
    }
}

fn adjacency(function: &MirFunction) -> Vec<Vec<usize>> {
    let mut edges = Vec::with_capacity(function.blocks.len());
    for block in &function.blocks {
        let Some(terminator) = &block.terminator else {
            edges.push(Vec::new());
            continue;
        };
        edges.push(terminator_successors(terminator));
    }
    edges
}

fn reachability(edges: &[Vec<usize>]) -> Vec<Vec<bool>> {
    let count = edges.len();
    let mut reach = vec![vec![false; count]; count];
    for (source, targets) in edges.iter().enumerate() {
        reach[source][source] = true;
        for target in targets {
            if *target < count {
                reach[source][*target] = true;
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
    reach
}

fn loop_edges(edges: &[Vec<usize>], reach: &[Vec<bool>]) -> Vec<(usize, usize)> {
    let count = edges.len();
    let mut loops = Vec::new();
    for (source, targets) in edges.iter().enumerate() {
        for target in targets {
            if *target >= count || *target == source {
                continue;
            }
            if reach[*target][source] {
                loops.push((source, *target));
            }
        }
    }
    loops
}

fn block_depth(index: usize, loops: &[(usize, usize)], reach: &[Vec<bool>]) -> u32 {
    let mut depth = 0_u32;
    for (source, target) in loops {
        if reach[*target][index] && reach[index][*source] {
            depth = depth.saturating_add(1);
        }
    }
    depth
}

fn depth_weight(depth: u32) -> u64 {
    match depth {
        0 => 1,
        1 => 10,
        2 => 100,
        _ => 1000,
    }
}

pub fn program_cost(program: &MirProgram) -> u64 {
    let mut total = 0_u64;
    for function in &program.functions {
        let edges = adjacency(function);
        let reach = reachability(&edges);
        let loops = loop_edges(&edges, &reach);
        for (index, block) in function.blocks.iter().enumerate() {
            let weight = depth_weight(block_depth(index, &loops, &reach));
            for instr in &block.instrs {
                let cost = weighted_cost(instr).saturating_mul(weight);
                total = total.saturating_add(cost);
            }
        }
    }
    total
}
