use super::Rules;
use super::cond_refine::{IntervalPair, refine_square, refine_var};
use super::cond_util::{
    constant_hi, constant_of, eval_int_compare, flip_op, is_comparison, negate_op,
};
use super::domain::State;
use super::expr::Value;
use bpc_parser::ast::{BinaryOp, Expr, ExprKind, UnaryOp};
use bpc_resolver::DefId;
use bpc_typecheck::Ty;

impl Rules<'_> {
    pub fn eval_condition(&mut self, expr: &Expr, state: State) -> (State, State) {
        match &expr.kind {
            ExprKind::Paren(inner) | ExprKind::Try(inner) => self.eval_condition(inner, state),
            ExprKind::Unary {
                op: UnaryOp::Not,
                operand,
            } => {
                let (then_state, else_state) = self.eval_condition(operand, state);
                (else_state, then_state)
            }
            ExprKind::Binary {
                op: BinaryOp::LogicalAnd,
                left,
                right,
            } => {
                let (left_then, left_else) = self.eval_condition(left, state);
                let (right_then, right_else) = self.eval_condition(right, left_then);
                let merged_else = Self::join_silent(&left_else, &right_else);
                (right_then, merged_else)
            }
            ExprKind::Binary {
                op: BinaryOp::LogicalOr,
                left,
                right,
            } => {
                let (left_then, left_else) = self.eval_condition(left, state);
                let (right_then, right_else) = self.eval_condition(right, left_else);
                let merged_then = Self::join_silent(&left_then, &right_then);
                (merged_then, right_else)
            }
            ExprKind::Binary { op, left, right } if is_comparison(*op) => {
                self.compare_refine(*op, left, right, &state)
            }
            _ => {
                let mut eval_state = state.clone();
                let value = self.eval_expr(expr, &mut eval_state, false);
                if value.secret {
                    self.report_secret_use(expr.span, "branching");
                }
                (state.clone(), state)
            }
        }
    }

    pub fn eval_compare_value(
        &mut self,
        expr: &Expr,
        op: BinaryOp,
        left: &Expr,
        right: &Expr,
        state: &mut State,
    ) -> Value {
        let left_value = self.eval_expr(left, state, false);
        let right_value = self.eval_expr(right, state, false);
        if left_value.secret || right_value.secret {
            self.report_secret_use(expr.span, "ordinary comparison");
        }
        self.clear_expr_unchecked(left, state);
        self.clear_expr_unchecked(right, state);
        self.resolve_send_comparison(left, right_value.interval.as_ref(), op, state);
        self.resolve_send_comparison(right, left_value.interval.as_ref(), op, state);
        self.resolve_wait_comparison(left, right_value.interval.as_ref(), op, state);
        self.resolve_wait_comparison(right, left_value.interval.as_ref(), flip_op(op), state);
        let secret = left_value.secret || right_value.secret;
        let truth = match (
            left_value.interval.as_ref().and_then(constant_of),
            right_value.interval.as_ref().and_then(constant_of),
        ) {
            (Some(a), Some(b)) => Some(eval_int_compare(op, a, b)),
            _ => None,
        };
        let tainted = left_value.tainted || right_value.tainted;
        Value {
            truth,
            secret,
            tainted,
            ..Value::plain()
        }
    }

    fn compare_refine(
        &mut self,
        op: BinaryOp,
        left: &Expr,
        right: &Expr,
        state: &State,
    ) -> (State, State) {
        let mut eval_state = state.clone();
        let left_value = self.eval_expr(left, &mut eval_state, false);
        let right_value = self.eval_expr(right, &mut eval_state, false);
        if left_value.secret || right_value.secret {
            self.report_secret_use(left.span, "branching");
        }
        let mut then_state = state.clone();
        let mut else_state = state.clone();
        self.clear_expr_unchecked(left, &mut then_state);
        self.clear_expr_unchecked(right, &mut then_state);
        self.clear_expr_unchecked(left, &mut else_state);
        self.clear_expr_unchecked(right, &mut else_state);
        self.resolve_send_comparison(left, right_value.interval.as_ref(), op, &mut then_state);
        self.resolve_send_comparison(right, left_value.interval.as_ref(), op, &mut then_state);
        self.resolve_send_comparison(left, right_value.interval.as_ref(), op, &mut else_state);
        self.resolve_send_comparison(right, left_value.interval.as_ref(), op, &mut else_state);
        self.resolve_wait_comparison(left, right_value.interval.as_ref(), op, &mut then_state);
        self.resolve_wait_comparison(
            right,
            left_value.interval.as_ref(),
            flip_op(op),
            &mut then_state,
        );
        self.resolve_wait_comparison(left, right_value.interval.as_ref(), op, &mut else_state);
        self.resolve_wait_comparison(
            right,
            left_value.interval.as_ref(),
            flip_op(op),
            &mut else_state,
        );
        if let Some((id, ty)) = self.guard_target(left, state) {
            refine_var(&mut then_state, id, &ty, op, right_value.interval.as_ref());
            refine_var(
                &mut else_state,
                id,
                &ty,
                negate_op(op),
                right_value.interval.as_ref(),
            );
        }
        if let Some((id, ty)) = self.guard_target(right, state) {
            let flipped = flip_op(op);
            refine_var(
                &mut then_state,
                id,
                &ty,
                flipped,
                left_value.interval.as_ref(),
            );
            refine_var(
                &mut else_state,
                id,
                &ty,
                negate_op(flipped),
                left_value.interval.as_ref(),
            );
        }
        self.refine_float_compare(
            op,
            left,
            right,
            (&left_value, &right_value),
            (&mut then_state, &mut else_state),
        );
        self.refine_resource(
            op,
            left,
            right,
            IntervalPair {
                left: left_value.interval.as_ref(),
                right: right_value.interval.as_ref(),
            },
            &mut then_state,
            &mut else_state,
        );
        if let Some(id) = self.square_var(left)
            && let Some(limit) = right_value.interval.as_ref().and_then(constant_hi)
        {
            refine_square(id, op, limit, &mut then_state);
        }
        if let Some(id) = self.square_var(right)
            && let Some(limit) = left_value.interval.as_ref().and_then(constant_hi)
        {
            refine_square(id, flip_op(op), limit, &mut then_state);
        }
        self.refine_relation(op, left, right, &mut then_state);
        self.refine_relation(negate_op(op), left, right, &mut else_state);
        (then_state, else_state)
    }

    fn refine_float_compare(
        &self,
        op: BinaryOp,
        left: &Expr,
        right: &Expr,
        values: (&Value, &Value),
        states: (&mut State, &mut State),
    ) {
        let (left_value, right_value) = values;
        let (then_state, else_state) = states;
        if self.expr_ty(left).is_float()
            && let Some(id) = self.var_def_peeled(left)
        {
            let ty = self.expr_ty(left);
            super::cond_refine::refine_float_var(
                then_state,
                id,
                &ty,
                op,
                right_value.float_interval.as_ref(),
            );
            super::cond_refine::refine_float_var(
                else_state,
                id,
                &ty,
                negate_op(op),
                right_value.float_interval.as_ref(),
            );
        }
        if self.expr_ty(right).is_float()
            && let Some(id) = self.var_def_peeled(right)
        {
            let ty = self.expr_ty(right);
            let flipped = flip_op(op);
            super::cond_refine::refine_float_var(
                then_state,
                id,
                &ty,
                flipped,
                left_value.float_interval.as_ref(),
            );
            super::cond_refine::refine_float_var(
                else_state,
                id,
                &ty,
                negate_op(flipped),
                left_value.float_interval.as_ref(),
            );
        }
    }

    fn guard_target(&mut self, expr: &Expr, state: &State) -> Option<(DefId, Ty)> {
        if let Some(id) = self.var_def_peeled(expr) {
            return Some((id, self.expr_ty(expr)));
        }
        let peeled = peel(expr);
        let ExprKind::Binary {
            op: BinaryOp::BitAnd,
            left,
            right,
        } = &peeled.kind
        else {
            return None;
        };
        let (var, mask) = if self.var_def_peeled(left).is_some() {
            (left, right)
        } else if self.var_def_peeled(right).is_some() {
            (right, left)
        } else {
            return None;
        };
        let id = self.var_def_peeled(var)?;
        let ty = self.expr_ty(var);
        let mut mask_state = state.clone();
        let mask_value = self
            .eval_expr(mask, &mut mask_state, false)
            .interval
            .and_then(|interval| constant_of(&interval))?;
        if mask_value < 0 {
            return None;
        }
        let interval = state.interval_of(id, &ty);
        if interval.const_lo()? < 0 {
            return None;
        }
        let cover = super::bit_interval::cover_bits(interval.const_hi()?)?;
        if cover & !mask_value != 0 {
            return None;
        }
        Some((id, ty))
    }
}

fn peel(expr: &Expr) -> &Expr {
    match &expr.kind {
        ExprKind::Paren(inner) => peel(inner),
        _ => expr,
    }
}
