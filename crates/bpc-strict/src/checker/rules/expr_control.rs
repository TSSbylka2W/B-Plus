use super::Rules;
use super::domain::State;
use super::expr::Value;
use super::flow::Outcome;
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::Expr;
impl Rules<'_> {
    pub(super) fn eval_if(
        &mut self,
        condition: &Expr,
        then_branch: &bpc_parser::ast::Block,
        else_branch: Option<&Expr>,
        state: &mut State,
    ) -> Value {
        let (then_state, else_state) = self.eval_condition(condition, state.clone());
        let then_outcome = self.analyze_block(then_branch, then_state, true);
        let else_outcome = match else_branch {
            Some(branch) => {
                let mut branch_state = else_state;
                let value = self.eval_expr(branch, &mut branch_state, false);
                Outcome {
                    state: Some(branch_state),
                    value,
                }
            }
            None => Outcome {
                state: Some(else_state),
                value: Value::plain(),
            },
        };
        self.join_outcomes(then_outcome, else_outcome, state)
    }

    pub(super) fn eval_match(
        &mut self,
        expr: &Expr,
        scrutinee: &Expr,
        arms: &[bpc_parser::ast::MatchArm],
        state: &mut State,
    ) -> Value {
        let scrutinee_value = self.eval_expr(scrutinee, state, false);
        self.consume_value(&scrutinee_value, state, scrutinee.span);
        if scrutinee_value.secret {
            self.report_secret_use(expr.span, "matching");
        }
        let base = state.clone();
        let mut outcomes = Vec::new();
        for arm in arms {
            outcomes.push(self.eval_match_arm(arm, &base, &scrutinee_value));
        }
        let mut iter = outcomes.into_iter();
        let Some(first) = iter.next() else {
            return Value::plain();
        };
        let mut merged = first;
        for outcome in iter {
            let merged_state = match (merged.state, outcome.state) {
                (Some(left), Some(right)) => Some(self.merge_states(&left, &right, expr.span)),
                (Some(only), None) | (None, Some(only)) => Some(only),
                (None, None) => None,
            };
            merged = Outcome {
                state: merged_state,
                value: merged.value.join(&outcome.value),
            };
        }
        Self::apply_outcome(merged, state)
    }

    fn eval_match_arm(
        &mut self,
        arm: &bpc_parser::ast::MatchArm,
        base: &State,
        scrutinee: &Value,
    ) -> Outcome {
        let mut arm_state = base.clone();
        self.push_scope(&arm_state);
        self.mark_pattern_bindings(&arm.pattern, arm.span, &mut arm_state, scrutinee);
        if let Some(guard) = &arm.guard {
            let (then_state, _else_state) = self.eval_condition(guard, arm_state);
            arm_state = then_state;
        }
        let value = self.eval_expr(&arm.body, &mut arm_state, false);
        if value.diverged {
            self.close_scope(None, arm.span);
            return Outcome { state: None, value };
        }
        self.close_scope(Some(&mut arm_state), arm.span);
        Outcome {
            state: Some(arm_state),
            value,
        }
    }

    fn mark_pattern_bindings(
        &mut self,
        pattern: &bpc_parser::ast::Pattern,
        span: ByteSpan,
        state: &mut State,
        source: &Value,
    ) {
        match pattern {
            bpc_parser::ast::Pattern::Identifier(name) => {
                let Some(id) = self.index.local_at(span, name) else {
                    return;
                };
                self.register_local(id);
                state.initialized.insert(id);
                if let Some(interval) = &source.interval {
                    state.intervals.insert(id, interval.clone());
                }
                if let Some(float_interval) = &source.float_interval {
                    state.float_intervals.insert(id, float_interval.clone());
                }
                state.structs.insert(id, super::domain::InitState::All);
                state.arrays.insert(id, super::domain::InitState::All);
            }
            bpc_parser::ast::Pattern::Variant { fields, .. } => {
                let plain = Value::plain();
                for field in fields {
                    self.mark_pattern_bindings(field, span, state, &plain);
                }
            }
            _ => {}
        }
    }

    pub(super) fn apply_outcome(outcome: Outcome, state: &mut State) -> Value {
        let mut value = outcome.value;
        if let Some(next) = outcome.state {
            *state = next;
            value.diverged = false;
        } else {
            value.diverged = true;
        }
        value
    }

    fn join_outcomes(&mut self, left: Outcome, right: Outcome, state: &mut State) -> Value {
        let span = ByteSpan::saturating_new(0, 0);
        let merged = Outcome {
            state: match (left.state, right.state) {
                (Some(a), Some(b)) => Some(self.merge_states(&a, &b, span)),
                (Some(only), None) | (None, Some(only)) => Some(only),
                (None, None) => None,
            },
            value: left.value.join(&right.value),
        };
        Self::apply_outcome(merged, state)
    }
}
