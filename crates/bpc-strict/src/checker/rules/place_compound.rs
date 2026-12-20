use super::Rules;
use super::domain::{
    InitState, Interval, State, add_interval, clamp_interval, div_interval, fits_interval,
    mul_interval, rem_interval, sub_interval,
};
use bpc_parser::ast::{AssignOp, BinaryOp, Expr};
use bpc_resolver::DefId;
use bpc_typecheck::Ty;
use std::collections::BTreeSet;

pub(super) struct CompoundOperands<'a> {
    pub(super) op: AssignOp,
    pub(super) left: Option<Interval>,
    pub(super) right: Option<Interval>,
    pub(super) ty: &'a Ty,
    pub(super) span: bpc_diagnostics::ByteSpan,
    pub(super) rhs: &'a Expr,
}

impl Rules<'_> {
    pub(super) fn compound_interval(
        &mut self,
        operands: CompoundOperands<'_>,
        state: &State,
    ) -> Option<Interval> {
        let CompoundOperands {
            op,
            left,
            right,
            ty,
            span,
            rhs,
        } = operands;
        let binary = match op {
            AssignOp::AddAssign => BinaryOp::Add,
            AssignOp::SubtractAssign => BinaryOp::Subtract,
            AssignOp::MultiplyAssign => BinaryOp::Multiply,
            AssignOp::DivideAssign => BinaryOp::Divide,
            AssignOp::RemainderAssign => BinaryOp::Remainder,
            _ => return None,
        };
        if matches!(binary, BinaryOp::Divide | BinaryOp::Remainder) {
            let excluded_zero = self.var_def_peeled(rhs).is_some_and(|id| {
                state
                    .excluded
                    .get(&id)
                    .is_some_and(|values| values.contains(&0))
            });
            if right
                .as_ref()
                .is_none_or(|iv| iv.contains_zero() && !excluded_zero)
            {
                if self.total {
                    self.report(
                        "E0449",
                        "divisor may be zero in a total function".to_owned(),
                        span,
                        "use a static range that excludes zero or guard the divisor before dividing",
                    );
                } else {
                    self.report(
                        "E0412",
                        "divisor may be zero".to_owned(),
                        span,
                        "guard the divisor so it is provably non-zero",
                    );
                }
                return None;
            }
        }
        let (Some(left), Some(right)) = (left, right) else {
            return None;
        };
        let result = match binary {
            BinaryOp::Add => add_interval(&left, &right),
            BinaryOp::Subtract => sub_interval(&left, &right),
            BinaryOp::Multiply => mul_interval(&left, &right),
            BinaryOp::Divide => div_interval(&left, &right),
            BinaryOp::Remainder => rem_interval(&left, &right),
            _ => None,
        };
        if self.total && !self.generic {
            let safe = result
                .as_ref()
                .is_some_and(|value| fits_interval(value, ty));
            if !safe {
                self.report(
                    "E0446",
                    "arithmetic in a total function may overflow".to_owned(),
                    span,
                    "narrow operands with static ranges so the result fits the integer type",
                );
            }
        }
        result.map(|value| clamp_interval(value, ty))
    }

    pub fn ensure_array_member(state: &mut State, id: DefId, index: u64) {
        match state.arrays.get_mut(&id) {
            Some(InitState::All) => {}
            Some(InitState::Elements(set)) => {
                set.insert(index);
            }
            Some(InitState::Members(_)) | None => {
                let mut set = BTreeSet::new();
                set.insert(index);
                state.arrays.insert(id, InitState::Elements(set));
            }
        }
    }
}
