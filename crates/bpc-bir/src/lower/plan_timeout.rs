use super::plan_machine::PlanIndex;
use crate::ids::{BlockId, RegId};
use crate::ir::{BirConst, BirInstr, BirTerminator};
use crate::lower::Lowerer;
use bpc_hir::HirTransition;
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::{IntKind, Ty};

const MAX_TIMEOUT_MS: u128 = 600_000;

impl Lowerer<'_> {
    pub fn emit_entered_now(&mut self, plan: &PlanIndex<'_>) {
        if let Some(now) = self.emit_monotonic(plan) {
            self.emit(BirInstr::Copy {
                dest: plan.entered_reg,
                source: now,
            });
        }
    }

    pub fn emit_monotonic(&mut self, plan: &PlanIndex<'_>) -> Option<RegId> {
        let function = plan.monotonic?;
        let callee = self.alloc_reg(Ty::Any);
        self.emit(BirInstr::FunctionRef {
            dest: callee,
            function,
        });
        let dest = self.alloc_reg(Ty::Int(IntKind::I64));
        self.emit(BirInstr::Call {
            dest,
            callee,
            args: Vec::new(),
        });
        Some(dest)
    }

    pub fn fill_timeout(
        &mut self,
        plan: &PlanIndex<'_>,
        state: usize,
        block: BlockId,
        continuation: BlockId,
        fallback: BlockId,
        wait: bool,
    ) {
        self.current = Some(block);
        let candidates = plan.hir.states[state]
            .transitions
            .iter()
            .filter(|transition| transition.timeout.is_some())
            .collect::<Vec<_>>();
        for transition in candidates {
            let next = self.new_block();
            self.emit_timeout_transition(plan, state, transition, next, continuation, wait);
            self.current = Some(next);
        }
        if self.current.is_some() {
            self.emit_goto(fallback);
        }
    }

    fn emit_timeout_transition(
        &mut self,
        plan: &PlanIndex<'_>,
        state: usize,
        transition: &HirTransition,
        next: BlockId,
        continuation: BlockId,
        wait: bool,
    ) {
        self.set_scope(&plan.state_maps[state]);
        let Some(timeout) = &transition.timeout else {
            return;
        };
        let ms = self.lower_expr(timeout);
        if self.current.is_none() || plan.monotonic.is_none() {
            self.emit_goto(next);
            return;
        }
        let zero = self.timeout_const(0);
        let upper = self.timeout_const(MAX_TIMEOUT_MS);
        let positive = self.timeout_compare(BinaryOp::Greater, ms, zero);
        let bounded = self.timeout_compare(BinaryOp::LessEqual, ms, upper);
        let valid = self.timeout_compare(BinaryOp::LogicalAnd, positive, bounded);
        let guard_block = self.new_block();
        let body = self.new_block();
        if wait {
            let wait_block = self.new_block();
            self.terminate(BirTerminator::Branch {
                condition: valid,
                then_block: wait_block,
                else_block: next,
            });
            self.emit_wait_loop(plan, ms, guard_block, wait_block, next);
        } else {
            let check_block = self.new_block();
            self.terminate(BirTerminator::Branch {
                condition: valid,
                then_block: check_block,
                else_block: next,
            });
            self.current = Some(check_block);
            self.emit_due_branch(plan, ms, guard_block, next);
        }
        self.current = Some(guard_block);
        self.emit_guard_branch(plan, state, transition, body, next);
        self.current = Some(body);
        self.emit_transition_body(plan, state, transition, continuation);
    }

    fn emit_wait_loop(
        &mut self,
        plan: &PlanIndex<'_>,
        ms: RegId,
        due_block: BlockId,
        wait_block: BlockId,
        next: BlockId,
    ) {
        self.current = Some(wait_block);
        let Some(now) = self.emit_monotonic(plan) else {
            self.emit_goto(next);
            return;
        };
        let elapsed = self.binary(BinaryOp::Subtract, now, plan.entered_reg);
        let due = self.timeout_compare(BinaryOp::GreaterEqual, elapsed, ms);
        self.terminate(BirTerminator::Branch {
            condition: due,
            then_block: due_block,
            else_block: wait_block,
        });
    }

    fn emit_due_branch(
        &mut self,
        plan: &PlanIndex<'_>,
        ms: RegId,
        due_block: BlockId,
        miss_block: BlockId,
    ) {
        let Some(now) = self.emit_monotonic(plan) else {
            self.emit_goto(miss_block);
            return;
        };
        let elapsed = self.binary(BinaryOp::Subtract, now, plan.entered_reg);
        let due = self.timeout_compare(BinaryOp::GreaterEqual, elapsed, ms);
        self.terminate(BirTerminator::Branch {
            condition: due,
            then_block: due_block,
            else_block: miss_block,
        });
    }

    fn emit_guard_branch(
        &mut self,
        plan: &PlanIndex<'_>,
        state: usize,
        transition: &HirTransition,
        body: BlockId,
        next: BlockId,
    ) {
        self.set_scope(&plan.state_maps[state]);
        if let Some(guard) = &transition.guard {
            let condition = self.lower_expr(guard);
            if self.current.is_some() {
                self.terminate(BirTerminator::Branch {
                    condition,
                    then_block: body,
                    else_block: next,
                });
            }
        } else {
            self.emit_goto(body);
        }
    }

    fn binary(&mut self, op: BinaryOp, left: RegId, right: RegId) -> RegId {
        let dest = self.alloc_reg(Ty::Int(IntKind::I64));
        self.emit(BirInstr::Binary {
            dest,
            op,
            left,
            right,
        });
        dest
    }

    fn timeout_compare(&mut self, op: BinaryOp, left: RegId, right: RegId) -> RegId {
        let dest = self.alloc_reg(Ty::Bool);
        self.emit(BirInstr::Binary {
            dest,
            op,
            left,
            right,
        });
        dest
    }

    fn timeout_const(&mut self, value: u128) -> RegId {
        self.emit_const(BirConst::Int(value), Ty::Int(IntKind::I64))
    }
}
