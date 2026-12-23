use super::Rules;
use super::cond_util::{constant_of, flip_op, integer_sqrt};
use super::domain::{
    Bound, Interval, ResourceKind, ResourceState, State, add_const, clamp_interval, max_lo, min_hi,
};
use bpc_parser::ast::{BinaryOp, Expr, ExprKind};
use bpc_resolver::DefId;
use bpc_typecheck::Ty;
#[derive(Clone, Copy)]
pub(super) struct IntervalPair<'a> {
    pub left: Option<&'a Interval>,
    pub right: Option<&'a Interval>,
}

impl Rules<'_> {
    pub(super) fn refine_resource(
        &self,
        op: BinaryOp,
        left: &Expr,
        right: &Expr,
        intervals: IntervalPair<'_>,
        then_state: &mut State,
        else_state: &mut State,
    ) {
        let left_single = intervals.left.and_then(constant_of);
        let right_single = intervals.right.and_then(constant_of);
        let (var, var_op) = if let (Some(id), Some(0)) = (self.var_def_peeled(left), right_single) {
            (id, op)
        } else if let (Some(0), Some(id)) = (left_single, self.var_def_peeled(right)) {
            (id, flip_op(op))
        } else {
            return;
        };
        let Some(ResourceState::Owned(kind)) = then_state.resources.get(&var).cloned() else {
            return;
        };
        let (fail_then, fail_else) = match kind {
            ResourceKind::Memory => match var_op {
                BinaryOp::Equal | BinaryOp::Less | BinaryOp::LessEqual => (true, false),
                BinaryOp::NotEqual | BinaryOp::Greater | BinaryOp::GreaterEqual => (false, true),
                _ => (false, false),
            },
            ResourceKind::File | ResourceKind::Socket => match var_op {
                BinaryOp::Less | BinaryOp::LessEqual => (true, false),
                BinaryOp::Greater | BinaryOp::GreaterEqual => (false, true),
                _ => (false, false),
            },
            ResourceKind::Task | ResourceKind::Unknown => (false, false),
        };
        if fail_then {
            then_state.resources.insert(var, ResourceState::Invalid);
        }
        if fail_else {
            else_state.resources.insert(var, ResourceState::Invalid);
        }
    }

    pub(super) fn clear_expr_unchecked(&self, expr: &Expr, state: &mut State) {
        match &expr.kind {
            ExprKind::Identifier(_) => {
                if let Some(id) = self.var_def(expr) {
                    state.unchecked.remove(&id);
                }
            }
            ExprKind::Binary { left, right, .. } => {
                self.clear_expr_unchecked(left, state);
                self.clear_expr_unchecked(right, state);
            }
            ExprKind::Unary { operand, .. } | ExprKind::Cast { operand, .. } => {
                self.clear_expr_unchecked(operand, state);
            }
            ExprKind::Paren(inner) | ExprKind::Try(inner) => {
                self.clear_expr_unchecked(inner, state);
            }
            ExprKind::Call { args, .. } => {
                for arg in args {
                    self.clear_expr_unchecked(arg, state);
                }
            }
            ExprKind::Index { object, index } => {
                self.clear_expr_unchecked(object, state);
                self.clear_expr_unchecked(index, state);
            }
            ExprKind::Member { object, .. } => self.clear_expr_unchecked(object, state),
            _ => {}
        }
    }

    pub(super) fn square_var(&self, expr: &Expr) -> Option<DefId> {
        let ExprKind::Binary {
            op: BinaryOp::Multiply,
            left,
            right,
        } = &expr.kind
        else {
            return None;
        };
        let ExprKind::Identifier(_) = &left.kind else {
            return None;
        };
        let ExprKind::Identifier(_) = &right.kind else {
            return None;
        };
        if left.kind != right.kind {
            return None;
        }
        self.var_def(left)
    }
}

pub(super) fn refine_var(
    state: &mut State,
    id: DefId,
    ty: &Ty,
    op: BinaryOp,
    other: Option<&Interval>,
) {
    let current = state.interval_of(id, ty);
    let mut next = current;
    if let Some(other) = other {
        match op {
            BinaryOp::Less => {
                if let Some(bound) = add_const(&other.hi, -1) {
                    next.hi = min_hi(&next.hi, &bound);
                }
            }
            BinaryOp::LessEqual => next.hi = min_hi(&next.hi, &other.hi),
            BinaryOp::Greater => {
                if let Some(bound) = add_const(&other.lo, 1) {
                    next.lo = max_lo(&next.lo, &bound);
                }
            }
            BinaryOp::GreaterEqual => next.lo = max_lo(&next.lo, &other.lo),
            BinaryOp::Equal => next = next.intersect(other),
            _ => {}
        }
        if op == BinaryOp::NotEqual
            && let Some(value) = constant_of(other)
        {
            state.excluded.entry(id).or_default().insert(value);
        }
    }
    let next = clamp_interval(next, ty);
    state.intervals.insert(id, next);
}

pub(super) fn refine_float_var(
    state: &mut State,
    id: DefId,
    ty: &Ty,
    op: BinaryOp,
    other: Option<&super::float_domain::FloatInterval>,
) {
    let Some(other) = other else {
        return;
    };
    let current = state.float_interval_of(id, ty);
    let next = current.refine_compare(op, other);
    state.float_intervals.insert(id, next);
}

pub(super) fn refine_square(id: DefId, op: BinaryOp, bound: i128, state: &mut State) {
    let limit = match op {
        BinaryOp::LessEqual => bound,
        BinaryOp::Less => bound.saturating_sub(1),
        _ => return,
    };
    if limit < 0 {
        return;
    }
    let Some(interval) = state.intervals.get_mut(&id) else {
        return;
    };
    if interval.const_lo().is_none_or(|lo| lo < 0) {
        return;
    }
    let root = integer_sqrt(limit);
    interval.hi = min_hi(&interval.hi, &Bound::Const(root));
}
