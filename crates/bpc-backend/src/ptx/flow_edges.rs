use crate::ptx::flow::{State, range, set};
use crate::ptx::flow_guard::comparison_of;
use crate::ptx::ranges::{LIM, Range};
use bpc_mir::{MirFunction, MirTerminator, MirVReg};
use bpc_parser::ast::BinaryOp;

pub(crate) fn edge_state(
    function: &MirFunction,
    block_index: usize,
    out: &State,
    target: usize,
) -> State {
    let Some(block) = function.blocks.get(block_index) else {
        return out.clone();
    };
    let Some(MirTerminator::Branch {
        condition,
        then_block,
        else_block,
    }) = &block.terminator
    else {
        return out.clone();
    };
    let Some((op, left, right, invert)) = comparison_of(block, *condition) else {
        return out.clone();
    };
    let truth = if target == then_block.index() {
        !invert
    } else if target == else_block.index() {
        invert
    } else {
        return out.clone();
    };
    refine(out, op, left, right, truth)
}

fn refine(state: &State, op: BinaryOp, left: MirVReg, right: MirVReg, truth: bool) -> State {
    let mut refined = state.clone();
    let left_range = range(state, left);
    let right_range = range(state, right);
    let Some((left_bound, right_bound)) =
        comparison_bounds(op, left_range, right_range, truth)
    else {
        return refined;
    };
    apply_bound(&mut refined, left, left_bound);
    apply_bound(&mut refined, right, right_bound);
    refined
}

fn apply_bound(state: &mut State, vreg: MirVReg, bound: Option<Range>) {
    let Some(bound) = bound else {
        return;
    };
    let current = state
        .get(vreg.index())
        .and_then(|value| *value)
        .map_or(bound, |value| value.intersect(bound).unwrap_or(value));
    set(state, vreg, current);
}

fn comparison_bounds(
    op: BinaryOp,
    left: Range,
    right: Range,
    truth: bool,
) -> Option<(Option<Range>, Option<Range>)> {
    let (left_bound, right_bound) = match (op, truth) {
        (BinaryOp::Less, true) => (
            (right.hi < LIM).then(|| Range::new(-LIM, right.hi - 1)),
            (left.lo > -LIM).then(|| Range::new(left.lo + 1, LIM)),
        ),
        (BinaryOp::Less, false) => (
            (right.lo > -LIM).then(|| Range::new(right.lo, LIM)),
            (left.hi < LIM).then(|| Range::new(-LIM, left.hi - 1)),
        ),
        (BinaryOp::LessEqual, true) => (
            (right.hi < LIM).then(|| Range::new(-LIM, right.hi)),
            (left.lo > -LIM).then(|| Range::new(left.lo, LIM)),
        ),
        (BinaryOp::LessEqual, false) => (
            (right.lo > -LIM).then(|| Range::new(right.lo + 1, LIM)),
            (left.hi < LIM).then(|| Range::new(-LIM, left.hi - 1)),
        ),
        (BinaryOp::Greater, true) => (
            (right.lo > -LIM).then(|| Range::new(right.lo + 1, LIM)),
            (left.hi < LIM).then(|| Range::new(-LIM, left.hi - 1)),
        ),
        (BinaryOp::Greater, false) => (
            (right.hi < LIM).then(|| Range::new(-LIM, right.hi)),
            (left.lo > -LIM).then(|| Range::new(left.lo, LIM)),
        ),
        (BinaryOp::GreaterEqual, true) => (
            (right.lo > -LIM).then(|| Range::new(right.lo, LIM)),
            (left.hi < LIM).then(|| Range::new(-LIM, left.hi)),
        ),
        (BinaryOp::GreaterEqual, false) => (
            (right.hi < LIM).then(|| Range::new(-LIM, right.hi - 1)),
            (left.lo > -LIM).then(|| Range::new(left.lo + 1, LIM)),
        ),
        (BinaryOp::Equal, true) | (BinaryOp::NotEqual, false) => {
            let hull = left.hull(right);
            (Some(hull), Some(hull))
        }
        _ => return None,
    };
    Some((left_bound, right_bound))
}

