use super::plan_machine::PlanIndex;
use crate::ids::{BlockId, RegId};
use crate::ir::{BirConst, BirInstr, BirTerminator};
use crate::lower::Lowerer;
use bpc_hir::HirProgram;
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::{IntKind, Ty};

pub struct StdinLoop {
    pub read: BlockId,
    pub check: Vec<BlockId>,
    pub entry: Vec<BlockId>,
    pub rows: Vec<Vec<BlockId>>,
    pub settle_dispatch: BlockId,
    pub settle: Vec<BlockId>,
}

pub fn stdin_event_names(hir: &HirProgram) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for state in &hir.states {
        for transition in &state.transitions {
            if transition.event == "always"
                || transition.event == "stdin"
                || transition.timeout.is_some()
            {
                continue;
            }
            if !names.contains(&transition.event) {
                names.push(transition.event.clone());
            }
        }
    }
    names
}

impl Lowerer<'_> {
    pub fn alloc_stdin_loop(&mut self, plan: &PlanIndex<'_>) -> StdinLoop {
        let states = plan.hir.states.len();
        let events = plan.stdin_events.len();
        let check = (0..events).map(|_| self.new_block()).collect();
        let entry = (0..events).map(|_| self.new_block()).collect();
        let rows = (0..events).map(|_| self.block_row(states)).collect();
        StdinLoop {
            read: self.new_block(),
            check,
            entry,
            rows,
            settle_dispatch: self.new_block(),
            settle: self.block_row(states),
        }
    }

    pub fn fill_stdin_loop(&mut self, plan: &PlanIndex<'_>, machine: &StdinLoop, eof: BlockId) {
        self.current = Some(machine.read);
        let event = self.alloc_reg(Ty::Int(IntKind::I64));
        self.emit(BirInstr::ReadEvent {
            dest: event,
            events: plan.stdin_events.clone(),
        });
        let zero = self.int_const(0);
        let at_eof = self.compare(BinaryOp::Equal, event, zero);
        let Some(first) = machine.check.first().copied() else {
            self.terminate(BirTerminator::Branch {
                condition: at_eof,
                then_block: eof,
                else_block: eof,
            });
            return;
        };
        self.terminate(BirTerminator::Branch {
            condition: at_eof,
            then_block: eof,
            else_block: first,
        });
        for (index, block) in machine.check.iter().enumerate() {
            self.current = Some(*block);
            if index + 1 == machine.check.len() {
                self.emit_goto(machine.entry[index]);
                continue;
            }
            let value = self.int_const(index + 1);
            let condition = self.compare(BinaryOp::Equal, event, value);
            self.terminate(BirTerminator::Branch {
                condition,
                then_block: machine.entry[index],
                else_block: machine.check[index + 1],
            });
        }
        for (index, entry) in machine.entry.iter().enumerate() {
            self.current = Some(*entry);
            self.fill_dispatch(plan.state_reg, &machine.rows[index]);
        }
        for (index, row) in machine.rows.iter().enumerate() {
            let name = &plan.stdin_events[index];
            for (state, block) in row.iter().enumerate() {
                self.current = Some(*block);
                let candidates = plan.hir.states[state]
                    .transitions
                    .iter()
                    .filter(|transition| transition.event == *name)
                    .collect::<Vec<_>>();
                self.emit_candidates(
                    plan,
                    state,
                    &candidates,
                    machine.settle_dispatch,
                    machine.read,
                );
            }
        }
        self.current = Some(machine.settle_dispatch);
        self.fill_dispatch(plan.state_reg, &machine.settle);
        for (state, block) in machine.settle.iter().enumerate() {
            self.current = Some(*block);
            let candidates = plan.hir.states[state]
                .transitions
                .iter()
                .filter(|transition| transition.event == "always")
                .collect::<Vec<_>>();
            self.emit_candidates(plan, state, &candidates, machine.read, machine.read);
        }
    }

    fn block_row(&mut self, count: usize) -> Vec<BlockId> {
        (0..count).map(|_| self.new_block()).collect()
    }

    fn int_const(&mut self, value: usize) -> RegId {
        let value = BirConst::Int(u128::try_from(value).unwrap_or(u128::MAX));
        self.emit_const(value, Ty::Int(IntKind::I64))
    }

    fn compare(&mut self, op: BinaryOp, left: RegId, right: RegId) -> RegId {
        let dest = self.alloc_reg(Ty::Bool);
        self.emit(BirInstr::Binary {
            dest,
            op,
            left,
            right,
        });
        dest
    }
}
