use crate::ids::{MirBlockId, MirVReg};
use crate::ir::{MirBlock, MirConst, MirFunction, MirInstr, MirTerminator, MirVRegInfo};
use crate::opt_stream_fusion_ops::{ValueFacts, ValueKey};
use crate::opt_tiling_loops::{TileLoop, find_loops};
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::{IntKind, Ty};

const TILE_SIZE: u64 = 64;
const MAX_TILED_LOOPS: usize = 8;

struct TileVregs {
    outer: MirVReg,
    outer_cmp: MirVReg,
    inner_cmp: MirVReg,
    difference: MirVReg,
    tile_cmp: MirVReg,
    tile_constant: MirVReg,
}

pub fn tile_loops(function: &mut MirFunction) {
    for _ in 0..MAX_TILED_LOOPS {
        if !tile_once(function) {
            break;
        }
    }
}

fn tile_once(function: &mut MirFunction) -> bool {
    let facts = ValueFacts::build(function);
    let loops = find_loops(function, &facts);
    for info in &loops {
        if apply_tiling(function, info) {
            return true;
        }
    }
    false
}

fn add_i64_vreg(function: &mut MirFunction) -> MirVReg {
    let id = MirVReg::new(function.vregs.len());
    function.vregs.push(MirVRegInfo {
        ty: Ty::Int(IntKind::I64),
        unique: false,
        disjoint: false,
    });
    id
}

fn append_block(function: &mut MirFunction, block: MirBlock) -> MirBlockId {
    let id = MirBlockId::new(function.blocks.len());
    function.blocks.push(block);
    id
}

fn header_condition(function: &MirFunction, header: usize) -> Option<MirVReg> {
    match function.blocks.get(header)?.terminator.as_ref()? {
        MirTerminator::Branch { condition, .. } => Some(*condition),
        _ => None,
    }
}

fn body_entry(function: &MirFunction, header: usize) -> Option<usize> {
    match function.blocks.get(header)?.terminator.as_ref()? {
        MirTerminator::Branch { then_block, .. } => Some(then_block.index()),
        _ => None,
    }
}

fn hoist_end_constant(function: &mut MirFunction, info: &TileLoop) -> bool {
    let Some(header) = function.blocks.get_mut(info.header) else {
        return false;
    };
    let Some(position) = header.instrs.iter().position(|instr| {
        matches!(
            instr,
            MirInstr::Const { dest, .. } if *dest == info.end
        )
    }) else {
        return false;
    };
    let instr = header.instrs.remove(position);
    let Some(preheader) = function.blocks.get_mut(info.preheader) else {
        return false;
    };
    preheader.instrs.push(instr);
    true
}

fn build_outer(
    function: &mut MirFunction,
    info: &TileLoop,
    regs: &TileVregs,
) -> (MirBlockId, MirBlockId) {
    let header = MirBlockId::new(info.header);
    let outer_body = append_block(
        function,
        MirBlock {
            instrs: vec![
                MirInstr::Copy {
                    dest: info.index,
                    source: regs.outer,
                },
                MirInstr::Const {
                    dest: regs.tile_constant,
                    value: MirConst::Int(TILE_SIZE),
                },
            ],
            terminator: Some(MirTerminator::Goto(header)),
        },
    );
    let outer_latch = append_block(
        function,
        MirBlock {
            instrs: vec![MirInstr::Copy {
                dest: regs.outer,
                source: info.index,
            }],
            terminator: None,
        },
    );
    let outer_header = append_block(
        function,
        MirBlock {
            instrs: vec![MirInstr::Binary {
                dest: regs.outer_cmp,
                op: info.op,
                left: regs.outer,
                right: info.end,
            }],
            terminator: Some(MirTerminator::Branch {
                condition: regs.outer_cmp,
                then_block: outer_body,
                else_block: MirBlockId::new(info.exit),
            }),
        },
    );
    if let Some(block) = function.blocks.get_mut(outer_latch.index()) {
        block.terminator = Some(MirTerminator::Goto(outer_header));
    }
    (outer_header, outer_latch)
}

fn rewrite_inner(
    function: &mut MirFunction,
    info: &TileLoop,
    condition: MirVReg,
    regs: &TileVregs,
    outer_latch: MirBlockId,
    body: usize,
) -> bool {
    let Some(header) = function.blocks.get_mut(info.header) else {
        return false;
    };
    let original = std::mem::take(&mut header.instrs);
    let capacity = original.len() + 3;
    let mut rewritten = Vec::with_capacity(capacity);
    let mut found = false;
    for instr in original {
        match instr {
            MirInstr::Binary {
                dest,
                op,
                left,
                right,
            } if dest == condition && op == info.op && left == info.index && right == info.end => {
                rewritten.push(MirInstr::Binary {
                    dest: regs.inner_cmp,
                    op,
                    left,
                    right,
                });
                found = true;
            }
            other => rewritten.push(other),
        }
    }
    if !found {
        header.instrs = rewritten;
        return false;
    }
    rewritten.push(MirInstr::Binary {
        dest: regs.difference,
        op: BinaryOp::Subtract,
        left: info.index,
        right: regs.outer,
    });
    rewritten.push(MirInstr::Binary {
        dest: regs.tile_cmp,
        op: BinaryOp::Less,
        left: regs.difference,
        right: regs.tile_constant,
    });
    rewritten.push(MirInstr::Binary {
        dest: condition,
        op: BinaryOp::LogicalAnd,
        left: regs.inner_cmp,
        right: regs.tile_cmp,
    });
    header.instrs = rewritten;
    header.terminator = Some(MirTerminator::Branch {
        condition,
        then_block: MirBlockId::new(body),
        else_block: outer_latch,
    });
    true
}

fn apply_tiling(function: &mut MirFunction, info: &TileLoop) -> bool {
    let Some(condition) = header_condition(function, info.header) else {
        return false;
    };
    let Some(body) = body_entry(function, info.header) else {
        return false;
    };
    if info.preheader >= function.blocks.len() {
        return false;
    }
    let regs = TileVregs {
        outer: add_i64_vreg(function),
        outer_cmp: add_i64_vreg(function),
        inner_cmp: add_i64_vreg(function),
        difference: add_i64_vreg(function),
        tile_cmp: add_i64_vreg(function),
        tile_constant: add_i64_vreg(function),
    };
    if info.hoist_end && !hoist_end_constant(function, info) {
        return false;
    }
    let (outer_header, outer_latch) = build_outer(function, info, &regs);
    let Some(preheader) = function.blocks.get_mut(info.preheader) else {
        return false;
    };
    match info.start_key {
        ValueKey::Const(value) => preheader.instrs.push(MirInstr::Const {
            dest: regs.outer,
            value: MirConst::Int(value),
        }),
        ValueKey::Reg(source) => preheader.instrs.push(MirInstr::Copy {
            dest: regs.outer,
            source,
        }),
    }
    preheader.terminator = Some(MirTerminator::Goto(outer_header));
    rewrite_inner(function, info, condition, &regs, outer_latch, body)
}
