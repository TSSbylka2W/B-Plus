use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr};
use crate::opt::defined_vreg;
use crate::opt_polyhedral_emit::{
    add_block, emit_binary, emit_const, emit_select, push_branch, push_const, push_copy, push_goto,
    rewrite_header_bound, set_header_else,
};
use crate::opt_polyhedral_nest::{Level, Nest};
use crate::opt_polyhedral_structure::StartValue;
use bpc_parser::ast::BinaryOp;

struct Blocks {
    headers: Vec<usize>,
    latches: Vec<usize>,
    init: usize,
    resets: Vec<usize>,
}

pub fn apply_tiles(function: &mut MirFunction, nest: &Nest, tiles: &[i64]) -> bool {
    let depth = nest.levels.len();
    if depth == 0 || tiles.len() != depth || tiles.iter().any(|tile| *tile <= 0) {
        return false;
    }
    let outer_preheader = nest.levels.first().map(|level| level.preheader);
    for level in &nest.levels {
        if defined_inside_nest(function, nest, level.end, outer_preheader) {
            return false;
        }
        if let StartValue::Register(source) = level.start
            && defined_inside_nest(function, nest, source, outer_preheader)
        {
            return false;
        }
        let start_is_index = function.blocks.get(level.preheader).is_some_and(|block| {
            block
                .instrs
                .get(level.start_position)
                .is_some_and(|instr| defined_vreg(instr) == Some(level.index))
        });
        if !start_is_index {
            return false;
        }
    }
    let blocks = reserve_blocks(function, depth);
    let tile_vars: Vec<MirVReg> = (0..depth)
        .map(|_| crate::opt_polyhedral_emit::fresh_i64(function))
        .collect();
    let original_exit = nest.levels.first().map_or(0, |level| level.exit);
    let last = depth.saturating_sub(1);
    initialize_outer(function, nest, &tile_vars, &blocks);
    for level_index in 0..depth {
        let Some(level) = nest.levels.get(level_index) else {
            return false;
        };
        if level_index > 0 {
            replace_start(
                function,
                level,
                tile_vars.get(level_index).copied().unwrap_or(level.index),
            );
            let bound = compute_bound(
                function,
                level.preheader,
                tile_vars[level_index],
                level.end,
                tiles[level_index],
            );
            rewrite_header_bound(function, level, bound);
        }
        build_tile_header(
            function,
            level,
            &tile_vars,
            tiles,
            &blocks,
            level_index,
            original_exit,
        );
        build_tile_latch(
            function,
            level,
            tile_vars[level_index],
            tiles[level_index],
            &blocks,
            level_index,
        );
    }
    let Some(first) = nest.levels.first() else {
        return false;
    };
    let tile_zero = tile_vars.first().copied().unwrap_or(first.index);
    push_copy(function, blocks.init, first.index, tile_zero);
    let bound_zero = compute_bound(function, blocks.init, tile_zero, first.end, tiles[0]);
    rewrite_header_bound(function, first, bound_zero);
    push_goto(function, blocks.init, first.header);
    set_header_else(function, first, blocks.latches[last]);
    for level_index in 0..last {
        if let Some(reset) = blocks.resets.get(level_index) {
            reset_inner_tiles(function, nest, &tile_vars, *reset, level_index, blocks.init);
        }
    }
    true
}

fn defined_inside_nest(
    function: &MirFunction,
    nest: &Nest,
    reg: MirVReg,
    allowed: Option<usize>,
) -> bool {
    nest.blocks.iter().any(|&block_index| {
        Some(block_index) != allowed
            && function.blocks.get(block_index).is_some_and(|block| {
                block
                    .instrs
                    .iter()
                    .any(|instr| defined_vreg(instr) == Some(reg))
            })
    })
}

fn reserve_blocks(function: &mut MirFunction, depth: usize) -> Blocks {
    let mut headers = Vec::with_capacity(depth);
    let mut latches = Vec::with_capacity(depth);
    for _ in 0..depth {
        headers.push(add_block(function, Vec::new()));
    }
    for _ in 0..depth {
        latches.push(add_block(function, Vec::new()));
    }
    let init = add_block(function, Vec::new());
    let mut resets = Vec::new();
    for _ in 0..depth.saturating_sub(1) {
        resets.push(add_block(function, Vec::new()));
    }
    Blocks {
        headers,
        latches,
        init,
        resets,
    }
}

fn initialize_outer(
    function: &mut MirFunction,
    nest: &Nest,
    tile_vars: &[MirVReg],
    blocks: &Blocks,
) {
    let Some(level) = nest.levels.first() else {
        return;
    };
    let Some(tile_zero) = tile_vars.first().copied() else {
        return;
    };
    emit_start(function, level.preheader, tile_zero, level.start);
    let Some(header_zero) = blocks.headers.first().copied() else {
        return;
    };
    push_goto(function, level.preheader, header_zero);
}

fn emit_start(function: &mut MirFunction, block: usize, dest: MirVReg, start: StartValue) {
    match start {
        StartValue::Constant(value) => push_const(function, block, dest, value),
        StartValue::Register(source) => push_copy(function, block, dest, source),
    }
}

fn replace_start(function: &mut MirFunction, level: &Level, tile: MirVReg) {
    if let Some(block) = function.blocks.get_mut(level.preheader)
        && let Some(instr) = block.instrs.get_mut(level.start_position)
    {
        *instr = MirInstr::Copy {
            dest: level.index,
            source: tile,
        };
    }
}

fn compute_bound(
    function: &mut MirFunction,
    block: usize,
    tile: MirVReg,
    end: MirVReg,
    size: i64,
) -> MirVReg {
    let limit = i64::MAX.saturating_sub(size);
    let max_register = emit_const(function, block, limit);
    let step_register = emit_const(function, block, size);
    let overflow = emit_binary(function, block, BinaryOp::Greater, tile, max_register);
    let sum = emit_binary(function, block, BinaryOp::Add, tile, step_register);
    let candidate = emit_select(function, block, overflow, end, sum);
    let under = emit_binary(function, block, BinaryOp::Less, candidate, end);
    emit_select(function, block, under, candidate, end)
}

fn build_tile_header(
    function: &mut MirFunction,
    level: &Level,
    tile_vars: &[MirVReg],
    tiles: &[i64],
    blocks: &Blocks,
    level_index: usize,
    original_exit: usize,
) {
    let Some(header) = blocks.headers.get(level_index).copied() else {
        return;
    };
    let Some(tile) = tile_vars.get(level_index).copied() else {
        return;
    };
    let condition = emit_binary(function, header, BinaryOp::Less, tile, level.end);
    let last = tiles.len().saturating_sub(1);
    let next_block = if level_index == last {
        blocks.init
    } else {
        blocks
            .resets
            .get(level_index)
            .copied()
            .unwrap_or(blocks.init)
    };
    let done_block = if level_index == 0 {
        original_exit
    } else {
        blocks
            .latches
            .get(level_index.saturating_sub(1))
            .copied()
            .unwrap_or(original_exit)
    };
    push_branch(function, header, condition, next_block, done_block);
}

fn build_tile_latch(
    function: &mut MirFunction,
    level: &Level,
    tile: MirVReg,
    size: i64,
    blocks: &Blocks,
    level_index: usize,
) {
    let Some(latch) = blocks.latches.get(level_index).copied() else {
        return;
    };
    let limit = i64::MAX.saturating_sub(size);
    let max_register = emit_const(function, latch, limit);
    let step_register = emit_const(function, latch, size);
    let overflow = emit_binary(function, latch, BinaryOp::Greater, tile, max_register);
    let sum = emit_binary(function, latch, BinaryOp::Add, tile, step_register);
    let next = emit_select(function, latch, overflow, level.end, sum);
    push_copy(function, latch, tile, next);
    if let Some(header) = blocks.headers.get(level_index).copied() {
        push_goto(function, latch, header);
    }
}

fn reset_inner_tiles(
    function: &mut MirFunction,
    nest: &Nest,
    tile_vars: &[MirVReg],
    block: usize,
    level_index: usize,
    init: usize,
) {
    for (index, level) in nest
        .levels
        .iter()
        .enumerate()
        .skip(level_index.saturating_add(1))
    {
        if let Some(tile) = tile_vars.get(index).copied() {
            emit_start(function, block, tile, level.start);
        }
    }
    push_goto(function, block, init);
}
