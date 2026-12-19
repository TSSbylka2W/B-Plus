use super::Rules;
use super::domain::{Bound, Interval, Relation, State, max_lo, min_hi};
use bpc_parser::ast::{BinaryOp, Expr};
use bpc_resolver::DefId;

const MAX_RELATIONS: usize = 64;

impl State {
    pub fn add_relation(&mut self, lo: DefId, hi: DefId, offset: i128) {
        if self.relations.len() >= MAX_RELATIONS {
            return;
        }
        if lo == hi && offset >= 0 {
            return;
        }
        let relation = Relation { lo, hi, offset };
        if !self.relations.contains(&relation) {
            self.relations.push(relation);
        }
    }

    pub fn invalidate_relations(&mut self, id: DefId) {
        self.relations
            .retain(|relation| relation.lo != id && relation.hi != id);
    }

    pub fn tighten_subtraction(
        &self,
        left: Option<DefId>,
        right: Option<DefId>,
        result: &mut Option<Interval>,
    ) {
        let (Some(left), Some(right)) = (left, right) else {
            return;
        };
        let Some(interval) = result.as_mut() else {
            return;
        };
        for relation in &self.relations {
            if relation.lo == left && relation.hi == right {
                interval.hi = min_hi(&interval.hi, &Bound::Const(relation.offset));
            }
            if relation.lo == right && relation.hi == left {
                interval.lo = max_lo(
                    &interval.lo,
                    &Bound::Const(relation.offset.saturating_neg()),
                );
            }
        }
    }
}

impl Rules<'_> {
    pub(super) fn tighten_subtraction_expr(
        &self,
        left: &Expr,
        right: &Expr,
        state: &State,
        result: &mut Option<Interval>,
    ) {
        state.tighten_subtraction(
            self.var_def_peeled(left),
            self.var_def_peeled(right),
            result,
        );
    }

    pub(super) fn refine_relation(
        &self,
        op: BinaryOp,
        left: &Expr,
        right: &Expr,
        state: &mut State,
    ) {
        let (Some(left_id), Some(right_id)) =
            (self.var_def_peeled(left), self.var_def_peeled(right))
        else {
            return;
        };
        match op {
            BinaryOp::Less => state.add_relation(left_id, right_id, -1),
            BinaryOp::LessEqual => state.add_relation(left_id, right_id, 0),
            BinaryOp::Greater => state.add_relation(right_id, left_id, -1),
            BinaryOp::GreaterEqual => state.add_relation(right_id, left_id, 0),
            BinaryOp::Equal => {
                state.add_relation(left_id, right_id, 0);
                state.add_relation(right_id, left_id, 0);
            }
            _ => {}
        }
    }
}
