use crate::ids::MirVReg;
use crate::ir::{MirConst, MirFunction, MirInstr, MirTerminator, MirVRegInfo};
use crate::opt_polyhedral_cache::is_rectangular;
use crate::opt_polyhedral_dep::Domain;
use crate::opt_polyhedral_emit::{emit_binary as emit, emit_const, emit_select, fresh_i64};
use crate::opt_polyhedral_nest::{Level, Nest};
use crate::opt_polyhedral_wavefront::wavefront_legal;
use crate::opt_polyhedral_wavefront_live::split_live;
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::{IntKind, Ty};

pub fn try_wavefront(function: &mut MirFunction, nest: &Nest, domain: &Domain) -> bool {
    if nest.levels.len() != 2 || !is_rectangular(nest) || !wavefront_legal(domain, &nest.accesses) {
        return false;
    }
    let (Some(outer), Some(inner)) = (nest.levels.first(), nest.levels.last()) else {
        return false;
    };
    if outer.index == inner.index {
        return false;
    }
    let (Some(start0), Some(start1)) = (
        outer.start_affine.as_constant(),
        inner.start_affine.as_constant(),
    ) else {
        return false;
    };
    let (Ok(start0), Ok(start1)) = (i64::try_from(start0), i64::try_from(start1)) else {
        return false;
    };
    if !safe_bounds(function, nest, outer.header, [outer.end, inner.end]) {
        return false;
    }
    let Some(t) = outer_start_value(function, outer, start0, start1) else {
        return false;
    };
    let outer_bound = emit_outer_bound(function, outer, inner);
    let Some((inner_bound, moved)) =
        init_inner_preheader(function, inner, outer, start0, t, start1)
    else {
        return false;
    };
    rewrite_condition(
        function,
        outer.header,
        outer.index,
        t,
        outer_bound,
        BinaryOp::Less,
    );
    rewrite_latch(function, outer.latch, outer.index, t);
    rewrite_condition(
        function,
        inner.header,
        inner.index,
        outer.index,
        inner_bound,
        BinaryOp::Less,
    );
    rewrite_latch(function, inner.latch, inner.index, outer.index);
    insert_body_skew(function, inner, outer.index, t, moved)
}

fn safe_bounds(function: &MirFunction, nest: &Nest, header: usize, bounds: [MirVReg; 2]) -> bool {
    let ranges = crate::opt_range::position_ranges(function);
    let Some(row) = ranges.get(header).and_then(|rows| rows.first()) else {
        return false;
    };
    let defined_inside = nest.blocks.iter().any(|&block| {
        function.blocks.get(block).is_some_and(|block| {
            block.instrs.iter().any(|instr| {
                let dest = crate::opt::defined_vreg(instr);
                bounds.iter().any(|reg| dest == Some(*reg))
            })
        })
    });
    if defined_inside {
        return false;
    }
    bounds.iter().all(|reg| {
        row.get(reg.index())
            .is_some_and(|range| range.lo >= i64::MIN / 4 && range.hi <= i64::MAX / 4)
    })
}

fn outer_start_value(
    function: &mut MirFunction,
    outer: &Level,
    start0: i64,
    start1: i64,
) -> Option<MirVReg> {
    let sum = start0.checked_add(start1)?;
    let t = fresh_i64(function);
    let block = function.blocks.get_mut(outer.preheader)?;
    let instr = block.instrs.get_mut(outer.start_position)?;
    if let MirInstr::Const { dest, value } = instr
        && *dest == outer.index
    {
        *value = MirConst::Int(sum.cast_unsigned());
    } else {
        return None;
    }
    block.instrs.push(MirInstr::Const {
        dest: t,
        value: MirConst::Int(sum.cast_unsigned()),
    });
    Some(t)
}

fn emit_outer_bound(function: &mut MirFunction, outer: &Level, inner: &Level) -> MirVReg {
    let block = outer.preheader;
    let sum = emit(function, block, BinaryOp::Add, outer.end, inner.end);
    let one = emit_const(function, block, 1);
    emit(function, block, BinaryOp::Subtract, sum, one)
}

fn init_inner_preheader(
    function: &mut MirFunction,
    inner: &Level,
    outer: &Level,
    start0: i64,
    t: MirVReg,
    start1: i64,
) -> Option<(MirVReg, Vec<MirInstr>)> {
    let block = inner.preheader;
    let original = function.blocks.get(block)?.instrs.clone();
    if !matches!(
        function.blocks.get(block)?.terminator,
        Some(MirTerminator::Goto(_))
    ) {
        return None;
    }
    let (keep, moved) = split_live(&original, outer.index, inner.index)?;
    let mut head = Vec::new();
    let one = const_into(function, &mut head, 1);
    let last_j = emit_into(function, &mut head, BinaryOp::Subtract, inner.end, one);
    let shift = emit_into(function, &mut head, BinaryOp::Subtract, t, last_j);
    let zero = const_into(function, &mut head, 0);
    let lower = if start0 == 0 {
        zero
    } else {
        const_into(function, &mut head, start0)
    };
    let positive = emit_into(function, &mut head, BinaryOp::Greater, shift, lower);
    let start = select_into(function, &mut head, positive, shift, lower);
    head.push(MirInstr::Copy {
        dest: outer.index,
        source: start,
    });
    head.extend(keep);
    if let Some(target) = function.blocks.get_mut(block) {
        target.instrs = head;
    }
    let delta = 1_i64.checked_sub(start1)?;
    let offset = emit_const(function, block, delta);
    let upper = emit(function, block, BinaryOp::Add, t, offset);
    let under = emit(function, block, BinaryOp::Less, upper, outer.end);
    Some((emit_select(function, block, under, upper, outer.end), moved))
}

fn insert_body_skew(
    function: &mut MirFunction,
    inner: &Level,
    outer_index: MirVReg,
    t: MirVReg,
    moved: Vec<MirInstr>,
) -> bool {
    let Some(block) = function.blocks.get_mut(inner.body) else {
        return false;
    };
    let mut prefix = Vec::with_capacity(moved.len() + 1);
    prefix.push(MirInstr::Binary {
        dest: inner.index,
        op: BinaryOp::Subtract,
        left: t,
        right: outer_index,
    });
    prefix.extend(moved);
    block.instrs.splice(0..0, prefix);
    true
}

fn rewrite_condition(
    function: &mut MirFunction,
    header: usize,
    old: MirVReg,
    new: MirVReg,
    bound: MirVReg,
    op: BinaryOp,
) {
    let Some(condition) = function
        .blocks
        .get(header)
        .and_then(|block| block.terminator.as_ref())
        .and_then(|terminator| match terminator {
            MirTerminator::Branch { condition, .. } => Some(*condition),
            _ => None,
        })
    else {
        return;
    };
    if let Some(block) = function.blocks.get_mut(header) {
        for instr in &mut block.instrs {
            if let MirInstr::Binary {
                dest,
                op: op_kind,
                left,
                right,
            } = instr
                && *dest == condition
                && *op_kind == op
                && *left == old
            {
                *left = new;
                *right = bound;
            }
        }
    }
}

fn rewrite_latch(function: &mut MirFunction, latch: usize, old: MirVReg, new: MirVReg) {
    if let Some(block) = function.blocks.get_mut(latch) {
        for instr in &mut block.instrs {
            if let MirInstr::Binary {
                dest,
                op: BinaryOp::Add,
                left,
                right,
            } = instr
                && *dest == old
                && (*left == old || *right == old)
            {
                *dest = new;
                if *left == old {
                    *left = new;
                } else {
                    *right = new;
                }
            }
        }
    }
}

fn fresh(function: &mut MirFunction) -> MirVReg {
    let id = MirVReg::new(function.vregs.len());
    function.vregs.push(MirVRegInfo {
        ty: Ty::Int(IntKind::I64),
        unique: false,
        disjoint: false,
    });
    id
}

fn const_into(function: &mut MirFunction, out: &mut Vec<MirInstr>, value: i64) -> MirVReg {
    let dest = fresh(function);
    out.push(MirInstr::Const {
        dest,
        value: MirConst::Int(value.cast_unsigned()),
    });
    dest
}

fn emit_into(
    function: &mut MirFunction,
    out: &mut Vec<MirInstr>,
    op: BinaryOp,
    left: MirVReg,
    right: MirVReg,
) -> MirVReg {
    let dest = fresh(function);
    out.push(MirInstr::Binary {
        dest,
        op,
        left,
        right,
    });
    dest
}

fn select_into(
    function: &mut MirFunction,
    out: &mut Vec<MirInstr>,
    condition: MirVReg,
    then_value: MirVReg,
    else_value: MirVReg,
) -> MirVReg {
    let dest = fresh(function);
    out.push(MirInstr::Select {
        dest,
        condition,
        then_value,
        else_value,
    });
    dest
}
