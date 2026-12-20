use crate::ids::{BlockId, RegId};
use crate::ir::{BirConst, BirInstr, BirTerminator};
use crate::lower::Lowerer;
use bpc_hir::{FunctionId, HirProgram, HirStateTarget, HirTransition};
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::{IntKind, Ty};

pub struct PlanIndex<'a> {
    pub hir: &'a HirProgram,
    pub state_maps: Vec<Vec<RegId>>,
    pub fire_maps: Vec<Vec<RegId>>,
    pub stdin_events: Vec<String>,
    pub state_reg: RegId,
    pub entered_reg: RegId,
    pub monotonic: Option<FunctionId>,
}

impl Lowerer<'_> {
    pub fn emit_machine(&mut self, plan: &PlanIndex<'_>, initial: BlockId) {
        let states = plan.hir.states.len();
        let fires = plan.hir.fires.len();
        let end = self.new_block();
        let mut settle = Vec::with_capacity(fires + 1);
        for _ in 0..=fires {
            settle.push(self.new_block_row(states));
        }
        let mut fire_targets = Vec::with_capacity(fires);
        for _ in 0..fires {
            fire_targets.push(self.new_block_row(states));
        }
        let mut dispatch = Vec::with_capacity(fires + 1);
        dispatch.push(initial);
        for _ in 1..=fires {
            dispatch.push(self.new_block());
        }
        let fire_dispatch = (0..fires).map(|_| self.new_block()).collect::<Vec<_>>();
        let mut stdin_loops = Vec::with_capacity(fires);
        for fire in &plan.hir.fires {
            if fire.event == "stdin" {
                stdin_loops.push(Some(self.alloc_stdin_loop(plan)));
            } else {
                stdin_loops.push(None);
            }
        }
        for (index, target_row) in fire_targets.iter().enumerate() {
            self.fill_fire_dispatch(
                plan,
                plan.state_reg,
                fire_dispatch[index],
                target_row,
                index,
                stdin_loops[index].as_ref().map(|machine| machine.read),
            );
        }
        for phase in 0..=fires {
            let fallback = if phase < fires {
                fire_dispatch[phase]
            } else {
                end
            };
            self.current = Some(dispatch[phase]);
            self.fill_dispatch(plan.state_reg, &settle[phase]);
            let wait = phase == fires;
            for (state, block) in settle[phase].iter().enumerate() {
                let has_timeout = plan.hir.states[state]
                    .transitions
                    .iter()
                    .any(|transition| transition.timeout.is_some());
                let timeout = has_timeout.then(|| self.new_block());
                let after = timeout.unwrap_or(fallback);
                self.fill_settle(plan, state, *block, dispatch[phase], after);
                if let Some(timeout) = timeout {
                    self.fill_timeout(plan, state, timeout, dispatch[phase], fallback, wait);
                }
            }
        }
        for (fire, target_row) in fire_targets.iter().enumerate() {
            let fail = if fire + 1 < fires {
                fire_dispatch[fire + 1]
            } else {
                end
            };
            if let Some(machine) = &stdin_loops[fire] {
                self.fill_stdin_loop(plan, machine, fail);
            }
            for (state, block) in target_row.iter().enumerate() {
                self.fill_fire(plan, fire, state, *block, dispatch[fire + 1], fail);
            }
        }
        self.current = Some(end);
        self.finish_return();
    }

    fn new_block_row(&mut self, count: usize) -> Vec<BlockId> {
        (0..count).map(|_| self.new_block()).collect()
    }

    pub fn fill_dispatch(&mut self, state_reg: RegId, targets: &[BlockId]) {
        self.emit_dispatch_range(state_reg, targets, 0);
    }

    fn emit_dispatch_range(&mut self, state_reg: RegId, targets: &[BlockId], offset: usize) {
        match targets {
            [] => {}
            [target] => self.emit_goto(*target),
            _ => {
                let mid = targets.len() / 2;
                let lower = self.new_block();
                let upper = self.new_block();
                let pivot = offset.saturating_add(mid);
                let value = self.emit_const(
                    BirConst::Int(u128::try_from(pivot).unwrap_or(u128::MAX)),
                    Ty::Int(IntKind::I64),
                );
                let condition = self.alloc_reg(Ty::Bool);
                self.emit(BirInstr::Binary {
                    dest: condition,
                    op: BinaryOp::Less,
                    left: state_reg,
                    right: value,
                });
                self.terminate(BirTerminator::Branch {
                    condition,
                    then_block: lower,
                    else_block: upper,
                });
                self.current = Some(lower);
                self.emit_dispatch_range(state_reg, &targets[..mid], offset);
                self.current = Some(upper);
                self.emit_dispatch_range(state_reg, &targets[mid..], pivot);
            }
        }
    }

    fn fill_settle(
        &mut self,
        plan: &PlanIndex<'_>,
        state: usize,
        block: BlockId,
        continuation: BlockId,
        timeout: BlockId,
    ) {
        self.current = Some(block);
        let state_item = &plan.hir.states[state];
        let candidates = state_item
            .transitions
            .iter()
            .filter(|transition| transition.event == "always")
            .collect::<Vec<_>>();
        self.emit_candidates(plan, state, &candidates, continuation, timeout);
    }

    fn fill_fire(
        &mut self,
        plan: &PlanIndex<'_>,
        fire: usize,
        state: usize,
        block: BlockId,
        continuation: BlockId,
        fallback: BlockId,
    ) {
        self.current = Some(block);
        let event = &plan.hir.fires[fire].event;
        let state_item = &plan.hir.states[state];
        let candidates = state_item
            .transitions
            .iter()
            .filter(|transition| transition.event == *event)
            .collect::<Vec<_>>();
        self.emit_candidates(plan, state, &candidates, continuation, fallback);
    }

    fn fill_fire_dispatch(
        &mut self,
        plan: &PlanIndex<'_>,
        state_reg: RegId,
        block: BlockId,
        targets: &[BlockId],
        fire: usize,
        stdin: Option<BlockId>,
    ) {
        self.current = Some(block);
        if let Some(fire_item) = plan.hir.fires.get(fire) {
            if let Some(map) = plan.fire_maps.get(fire) {
                self.set_scope(map);
            }
            for arg in &fire_item.args {
                let _ = self.lower_expr(arg);
            }
        }
        if let Some(read) = stdin {
            self.emit_goto(read);
            return;
        }
        self.fill_dispatch(state_reg, targets);
    }

    pub fn emit_candidates(
        &mut self,
        plan: &PlanIndex<'_>,
        state: usize,
        candidates: &[&HirTransition],
        continuation: BlockId,
        fallback: BlockId,
    ) {
        self.set_scope(&plan.state_maps[state]);
        for transition in candidates {
            let body = self.new_block();
            if let Some(guard) = &transition.guard {
                let next = self.new_block();
                let condition = self.lower_expr(guard);
                if self.current.is_some() {
                    self.terminate(BirTerminator::Branch {
                        condition,
                        then_block: body,
                        else_block: next,
                    });
                }
                self.current = Some(body);
                self.emit_transition_body(plan, state, transition, continuation);
                self.current = Some(next);
            } else {
                self.emit_goto(body);
                self.current = Some(body);
                self.emit_transition_body(plan, state, transition, continuation);
                return;
            }
        }
        self.emit_goto(fallback);
    }

    pub(super) fn emit_transition_body(
        &mut self,
        plan: &PlanIndex<'_>,
        state: usize,
        transition: &HirTransition,
        continuation: BlockId,
    ) {
        let self_target = matches!(transition.target, HirStateTarget::SelfState)
            || target_index(transition) == Some(state);
        if self_target {
            self.run_body(plan, state, transition);
            if plan.monotonic.is_some() {
                self.emit_entered_now(plan);
            }
        } else {
            self.run_blocks(plan, state, &plan.hir.states[state].exits);
            self.run_body(plan, state, transition);
            if self.current.is_some() {
                let target = match transition.target {
                    HirStateTarget::SelfState => state,
                    HirStateTarget::State(id) => id.index(),
                };
                self.emit_state_assignment(plan, target);
                if let Some(target_state) = plan.hir.states.get(target) {
                    self.run_blocks(plan, target, &target_state.entries);
                }
            }
        }
        if self.current.is_some() {
            self.emit_goto(continuation);
        }
    }

    fn run_body(&mut self, plan: &PlanIndex<'_>, state: usize, transition: &HirTransition) {
        if let Some(body) = &transition.body {
            self.set_scope(&plan.state_maps[state]);
            let _ = self.lower_block(body);
        }
    }

    fn run_blocks(&mut self, plan: &PlanIndex<'_>, state: usize, blocks: &[bpc_hir::HirBlock]) {
        self.set_scope(&plan.state_maps[state]);
        self.emit_blocks(blocks);
    }

    fn emit_state_assignment(&mut self, plan: &PlanIndex<'_>, target: usize) {
        let value = self.emit_const(
            BirConst::Int(u128::try_from(target).unwrap_or(u128::MAX)),
            Ty::Int(IntKind::I64),
        );
        self.emit(BirInstr::Copy {
            dest: plan.state_reg,
            source: value,
        });
        self.emit_entered_now(plan);
    }
}

fn target_index(transition: &HirTransition) -> Option<usize> {
    match transition.target {
        HirStateTarget::SelfState => None,
        HirStateTarget::State(id) => Some(id.index()),
    }
}
