use super::Rules;
use super::cond_util::constant_of;
use super::domain::State;
use bpc_parser::ast::{BinaryOp, Expr, ExprKind};
use bpc_resolver::DefId;
use bpc_typecheck::Ty;

impl Rules<'_> {
    pub(super) fn guard_target(&mut self, expr: &Expr, state: &State) -> Option<(DefId, Ty)> {
        if let Some(id) = self.var_def_peeled(expr)
            && self.def_kind(id) != Some(bpc_resolver::DefKind::Const)
        {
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
        if self.def_kind(id) == Some(bpc_resolver::DefKind::Const) {
            return None;
        }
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
