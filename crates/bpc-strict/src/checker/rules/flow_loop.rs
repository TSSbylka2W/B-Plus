use super::Rules;
use super::domain::{Bound, InitState, Interval, State, add_const, clamp_interval};
use super::expr::Value;
use super::flow::Outcome;
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{Block, Expr, ExprKind, ForRangeStmt, Stmt, StmtKind};
use bpc_typecheck::Ty;
impl Rules<'_> {
    pub(super) fn analyze_for_range(
        &mut self,
        span: ByteSpan,
        for_range: &ForRangeStmt,
        mut state: State,
    ) -> Outcome {
        let start_value = self.eval_expr(&for_range.start, &mut state, false);
        self.consume_value(&start_value, &state, for_range.start.span);
        let end_value = self.eval_expr(&for_range.end, &mut state, false);
        self.consume_value(&end_value, &state, for_range.end.span);
        let Some(var) = self.index.local_at(span, &for_range.name) else {
            return Outcome {
                state: Some(state),
                value: Value::plain(),
            };
        };
        let ty = self.int_ty(&for_range.start);
        let lo = start_value
            .interval
            .as_ref()
            .map_or(Bound::NegInf, |interval| interval.lo.clone());
        let end_hi = end_value
            .interval
            .as_ref()
            .map_or(Bound::PosInf, |interval| interval.hi.clone());
        let hi = if for_range.inclusive {
            end_hi
        } else {
            shift_hi(&end_hi, -1)
        };
        let var_interval = clamp_interval(Interval { lo, hi }, &ty);
        state.initialized.insert(var);
        state.invalidate_relations(var);
        state.intervals.insert(var, var_interval.clone());
        let entry = state.clone();
        let mut input = state;
        let mut breaks = Vec::new();
        for iteration in 0..8 {
            let mut body_in = input.clone();
            body_in.intervals.insert(var, var_interval.clone());
            body_in.initialized.insert(var);
            self.loops.push(super::LoopFrame {
                breaks: Vec::new(),
                continues: Vec::new(),
            });
            let outcome = self.analyze_block(&for_range.body, body_in, false);
            let frame = self.loops.pop().unwrap_or(super::LoopFrame {
                breaks: Vec::new(),
                continues: Vec::new(),
            });
            breaks.extend(frame.breaks);
            let mut backs = Vec::new();
            if let Some(back) = outcome.state {
                backs.push(back);
            }
            backs.extend(frame.continues);
            let Some(back) = join_silent_many(&backs) else {
                break;
            };
            let mut next = self.merge_loop_states(&entry, &back, span);
            next.intervals.insert(var, var_interval.clone());
            next.initialized.insert(var);
            let next = if next == input {
                input.clone()
            } else if iteration >= 5 {
                Rules::widen_states(&input, &next)
            } else {
                next
            };
            if next == input {
                break;
            }
            input = next;
        }
        let mut exit = input;
        if !breaks.is_empty() {
            let mut states = vec![exit.clone()];
            states.extend(breaks);
            exit = self.join_states(&states, span).unwrap_or(exit);
        }
        let mut then_state = exit.clone();
        then_state.intervals.insert(var, var_interval);
        then_state.initialized.insert(var);
        self.apply_fill(&for_range.body, &then_state, &mut exit);
        Outcome {
            state: Some(exit),
            value: Value::plain(),
        }
    }

    pub(super) fn analyze_while_loop(
        &mut self,
        condition: &Expr,
        body: &Block,
        state: State,
        step: Option<&Stmt>,
        span: ByteSpan,
    ) -> Outcome {
        self.check_while_termination(condition, body, span);
        let entry = state.clone();
        let mut input = state;
        let mut breaks = Vec::new();
        for iteration in 0..8 {
            let (then_state, _else_state) = self.eval_condition(condition, input.clone());
            self.loops.push(super::LoopFrame {
                breaks: Vec::new(),
                continues: Vec::new(),
            });
            let outcome = self.analyze_block(body, then_state, false);
            let frame = self.loops.pop().unwrap_or(super::LoopFrame {
                breaks: Vec::new(),
                continues: Vec::new(),
            });
            breaks.extend(frame.breaks);
            let mut backs = Vec::new();
            if let Some(back) = outcome.state {
                backs.push(back);
            }
            backs.extend(frame.continues);
            let Some(back) = join_silent_many(&backs) else {
                break;
            };
            let back = if let Some(step) = step {
                let step_outcome = self.analyze_stmt(step, back);
                match step_outcome.state {
                    Some(state) => state,
                    None => break,
                }
            } else {
                back
            };
            let mut next = self.merge_loop_states(&entry, &back, span);
            if next == input {
                break;
            }
            if iteration >= 5 {
                next = Rules::widen_states(&input, &next);
            }
            if next == input {
                break;
            }
            input = next;
        }
        let (final_then, final_else) = self.eval_condition(condition, input);
        let mut exit = final_else;
        if !breaks.is_empty() {
            let mut states = vec![exit.clone()];
            states.extend(breaks);
            exit = self.join_states(&states, span).unwrap_or(exit);
        }
        self.apply_fill(body, &final_then, &mut exit);
        Outcome {
            state: Some(exit),
            value: Value::plain(),
        }
    }

    pub(super) fn analyze_loop(&mut self, body: &Block, state: State, span: ByteSpan) -> Outcome {
        self.check_loop_termination(None, body, span);
        let entry = state.clone();
        let mut input = state;
        let mut breaks = Vec::new();
        for iteration in 0..8 {
            self.loops.push(super::LoopFrame {
                breaks: Vec::new(),
                continues: Vec::new(),
            });
            let outcome = self.analyze_block(body, input.clone(), false);
            let frame = self.loops.pop().unwrap_or(super::LoopFrame {
                breaks: Vec::new(),
                continues: Vec::new(),
            });
            breaks.extend(frame.breaks);
            let mut backs = Vec::new();
            if let Some(back) = outcome.state {
                backs.push(back);
            }
            backs.extend(frame.continues);
            let Some(back) = join_silent_many(&backs) else {
                break;
            };
            let mut next = self.merge_loop_states(&entry, &back, span);
            if next == input {
                break;
            }
            if iteration >= 5 {
                next = Rules::widen_states(&input, &next);
            }
            if next == input {
                break;
            }
            input = next;
        }
        let exit = if breaks.is_empty() {
            None
        } else {
            self.join_states(&breaks, span)
        };
        Outcome {
            state: exit,
            value: Value::plain(),
        }
    }

    fn apply_fill(&self, body: &Block, then_state: &State, state: &mut State) {
        for statement in &body.statements {
            let StmtKind::Expr(expr) = &statement.kind else {
                continue;
            };
            let ExprKind::Assign { target, .. } = &expr.kind else {
                continue;
            };
            let ExprKind::Index { object, index } = &target.kind else {
                continue;
            };
            let Some(array) = self.root_var_def(object) else {
                continue;
            };
            let Some(index_var) = self.var_def_peeled(index) else {
                continue;
            };
            let length = match self.expr_ty(object) {
                Ty::Array {
                    length: Some(length),
                    ..
                } => Some(length),
                _ => state.slice_lens.get(&array).copied(),
            };
            let Some(length) = length.filter(|length| *length > 0) else {
                continue;
            };
            let interval = then_state.interval_of(index_var, &self.expr_ty(index));
            let lo_ok = matches!(&interval.lo, Bound::Const(value) if *value <= 0)
                || matches!(&interval.lo, Bound::Len(_, offset) if *offset <= 0);
            let max_index = i128::from(length) - 1;
            let hi_ok = matches!(&interval.hi, Bound::Const(value) if *value >= max_index);
            if lo_ok && hi_ok {
                state.arrays.insert(array, InitState::All);
                state.initialized.insert(array);
            }
        }
    }
}

fn shift_hi(bound: &Bound, delta: i128) -> Bound {
    add_const(bound, delta).unwrap_or(match bound {
        Bound::NegInf => Bound::NegInf,
        _ => Bound::PosInf,
    })
}

fn join_silent_many(states: &[State]) -> Option<State> {
    let mut iter = states.iter();
    let first = iter.next()?.clone();
    let mut merged = first;
    for state in iter {
        merged = Rules::join_silent(&merged, state);
    }
    Some(merged)
}
