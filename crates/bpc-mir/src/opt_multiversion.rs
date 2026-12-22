use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr, MirTerminator};
use crate::opt_hw_model::HwModel;
use crate::opt_multiversion_remap::{fresh, remap};
use crate::opt_polyhedral_emit::{add_block, emit_const, push_branch, push_goto, push_instr};
use crate::opt_stream_fusion_loops::{LoopInfo, analyze_loops, predecessors};
use crate::opt_stream_fusion_ops::ValueFacts;
use bpc_parser::ast::BinaryOp;

const MAX_BODY_INSTRS: usize = 24;
const MAX_TRIPS: i128 = 1 << 40;
const MAX_SPLITS: usize = 64;

pub fn split_loops(function: &mut MirFunction, model: &HwModel) -> bool {
    let width = model.register_block(1).clamp(2, 8);
    let mut changed = false;
    for _ in 0..MAX_SPLITS {
        if !split_once(function, width) {
            break;
        }
        changed = true;
    }
    changed
}

fn split_once(function: &mut MirFunction, width: i64) -> bool {
    let facts = ValueFacts::build(function);
    let preds = predecessors(function);
    let loops = analyze_loops(function, &preds, &facts);
    for info in &loops {
        if let Some((inclusive, end)) = eligible(function, info) {
            return split(function, info, inclusive, end, width);
        }
    }
    false
}

fn eligible(function: &MirFunction, info: &LoopInfo) -> Option<(bool, MirVReg)> {
    let body = function.blocks.get(info.body)?;
    if body.instrs.is_empty() || body.instrs.len() > MAX_BODY_INSTRS {
        return None;
    }
    if body.instrs.iter().any(|instr| {
        !matches!(
            instr,
            MirInstr::Const { .. }
                | MirInstr::Copy { .. }
                | MirInstr::Binary { .. }
                | MirInstr::Unary { .. }
                | MirInstr::Cast { .. }
                | MirInstr::SlotAddr { .. }
                | MirInstr::Offset { .. }
                | MirInstr::Index { .. }
                | MirInstr::Load { .. }
                | MirInstr::Store { .. }
                | MirInstr::Select { .. }
        )
    }) {
        return None;
    }
    if !matches!(body.terminator, Some(MirTerminator::Goto(target)) if target.index() == info.latch)
    {
        return None;
    }
    let (inclusive, end) = header_bound(function, info)?;
    let ranges = crate::opt_range::position_ranges(function);
    let range = ranges.get(info.header)?.first()?.get(info.index.index())?;
    if i128::from(range.hi) - i128::from(range.lo) > MAX_TRIPS {
        return None;
    }
    Some((inclusive, end))
}

fn header_bound(function: &MirFunction, info: &LoopInfo) -> Option<(bool, MirVReg)> {
    let block = function.blocks.get(info.header)?;
    let condition = match block.terminator.as_ref()? {
        MirTerminator::Branch { condition, .. } => *condition,
        _ => return None,
    };
    for instr in &block.instrs {
        if let MirInstr::Binary {
            dest,
            op,
            left,
            right,
        } = instr
            && *dest == condition
            && *left == info.index
            && matches!(op, BinaryOp::Less | BinaryOp::LessEqual)
        {
            return Some((*op == BinaryOp::LessEqual, *right));
        }
    }
    None
}

fn split(
    function: &mut MirFunction,
    info: &LoopInfo,
    inclusive: bool,
    end: MirVReg,
    width: i64,
) -> bool {
    let header_main = add_block(function, Vec::new());
    let main_latch = add_block(function, Vec::new());
    let mut bodies = Vec::new();
    for _ in 0..width {
        bodies.push(add_block(function, Vec::new()));
    }
    let remaining = fresh(
        function,
        bpc_typecheck::Ty::Int(bpc_typecheck::IntKind::I64),
    );
    init_remaining(function, info, end, remaining, inclusive);
    let Some(header_map) = build_main_header(
        function,
        info,
        header_main,
        bodies.first().copied(),
        remaining,
        width,
    ) else {
        return false;
    };
    for (step, block) in bodies.iter().copied().enumerate() {
        let next = bodies.get(step + 1).copied().unwrap_or(main_latch);
        if !duplicate_body(function, info, block, next, step, &header_map) {
            return false;
        }
    }
    build_main_latch(function, info, main_latch, header_main, remaining, width);
    push_goto(function, info.preheader, header_main);
    true
}

fn init_remaining(
    function: &mut MirFunction,
    info: &LoopInfo,
    end: MirVReg,
    remaining: MirVReg,
    inclusive: bool,
) {
    let block = info.preheader;
    let diff = crate::opt_polyhedral_emit::emit_binary(
        function,
        block,
        BinaryOp::Subtract,
        end,
        info.index,
    );
    let count = if inclusive {
        let one = emit_const(function, block, 1);
        crate::opt_polyhedral_emit::emit_binary(function, block, BinaryOp::Add, diff, one)
    } else {
        diff
    };
    push_instr(
        function,
        block,
        MirInstr::Copy {
            dest: remaining,
            source: count,
        },
    );
}

pub fn build_main_header(
    function: &mut MirFunction,
    info: &LoopInfo,
    header_main: usize,
    first_body: Option<usize>,
    remaining: MirVReg,
    width: i64,
) -> Option<Vec<(MirVReg, MirVReg)>> {
    let first_body = first_body?;
    let header = function.blocks.get(info.header)?.clone();
    let map = Vec::new();
    for instr in &header.instrs {
        let remapped = remap(instr, &map, info.index, info.index)?;
        push_instr(function, header_main, remapped);
    }
    let step = emit_const(function, header_main, width);
    let condition = crate::opt_polyhedral_emit::emit_binary(
        function,
        header_main,
        BinaryOp::GreaterEqual,
        remaining,
        step,
    );
    push_branch(function, header_main, condition, first_body, info.header);
    Some(map)
}

fn duplicate_body(
    function: &mut MirFunction,
    info: &LoopInfo,
    block: usize,
    next: usize,
    step: usize,
    header_map: &[(MirVReg, MirVReg)],
) -> bool {
    let source = match function.blocks.get(info.body) {
        Some(block) => block.instrs.clone(),
        None => return false,
    };
    let index = if step == 0 {
        info.index
    } else {
        let offset = emit_const(function, block, i64::try_from(step).unwrap_or(0));
        crate::opt_polyhedral_emit::emit_binary(function, block, BinaryOp::Add, info.index, offset)
    };
    let map = header_map.to_vec();
    for instr in &source {
        let Some(remapped) = remap(instr, &map, info.index, index) else {
            return false;
        };
        push_instr(function, block, remapped);
    }
    push_goto(function, block, next);
    true
}

fn build_main_latch(
    function: &mut MirFunction,
    info: &LoopInfo,
    latch: usize,
    header_main: usize,
    remaining: MirVReg,
    width: i64,
) {
    let step = emit_const(function, latch, width);
    let advanced =
        crate::opt_polyhedral_emit::emit_binary(function, latch, BinaryOp::Add, info.index, step);
    push_instr(
        function,
        latch,
        MirInstr::Copy {
            dest: info.index,
            source: advanced,
        },
    );
    let step = emit_const(function, latch, width);
    let new_remaining = crate::opt_polyhedral_emit::emit_binary(
        function,
        latch,
        BinaryOp::Subtract,
        remaining,
        step,
    );
    push_instr(
        function,
        latch,
        MirInstr::Copy {
            dest: remaining,
            source: new_remaining,
        },
    );
    push_goto(function, latch, header_main);
}
