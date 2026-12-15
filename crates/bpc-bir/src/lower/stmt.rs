use super::{LoopTargets, Lowerer};
use crate::ir::{BirConst, BirInstr, BirTerminator};
use bpc_hir::{HirBlock, HirExpr, HirStmt, HirStmtKind};
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::Ty;

impl Lowerer<'_> {
    pub fn lower_stmt(&mut self, statement: &HirStmt) {
        match &statement.kind {
            HirStmtKind::Let { local, init } => {
                let dest = self.local_reg(*local);
                if let Some(init) = init {
                    let value = self.lower_expr(init);
                    if self.current.is_some() {
                        self.emit(BirInstr::Copy {
                            dest,
                            source: value,
                        });
                    }
                }
            }
            HirStmtKind::Expr(expr) => {
                let _ = self.lower_expr(expr);
            }
            HirStmtKind::ForRange {
                local,
                start,
                end,
                inclusive,
                body,
            } => self.lower_for_range(*local, start, end, *inclusive, body),
            HirStmtKind::ForC {
                init,
                condition,
                step,
                body,
            } => self.lower_for_c(init, condition, step, body),
            HirStmtKind::While { condition, body } => self.lower_while(condition, body),
            HirStmtKind::Loop(body) => self.lower_loop(body),
            HirStmtKind::PropertyAssign { value, .. } => {
                let _ = self.lower_expr(value);
                self.error(
                    "E0603",
                    "property assignment is only valid inside a pipeline".to_owned(),
                    statement.span,
                    "move the statement into a pipeline resource or pass",
                );
            }
        }
    }

    fn lower_for_range(
        &mut self,
        local: bpc_hir::LocalId,
        start: &HirExpr,
        end: &HirExpr,
        inclusive: bool,
        body: &HirBlock,
    ) {
        let start = self.lower_expr(start);
        let end = self.lower_expr(end);
        let counter = self.local_reg(local);
        let cond_block = self.new_block();
        let body_block = self.new_block();
        let step_block = self.new_block();
        let exit_block = self.new_block();
        if self.current.is_some() {
            self.emit(BirInstr::Copy {
                dest: counter,
                source: start,
            });
            self.emit_goto(cond_block);
        }
        self.current = Some(cond_block);
        let ty = self.reg_ty(counter);
        let one = self.emit_const(BirConst::Int(1), ty);
        let condition = self.alloc_reg(Ty::Bool);
        let op = if inclusive {
            BinaryOp::LessEqual
        } else {
            BinaryOp::Less
        };
        self.emit(BirInstr::Binary {
            dest: condition,
            op,
            left: counter,
            right: end,
        });
        self.terminate(BirTerminator::Branch {
            condition,
            then_block: body_block,
            else_block: exit_block,
        });
        self.loops.push(LoopTargets {
            break_block: exit_block,
            continue_block: step_block,
        });
        self.current = Some(body_block);
        let _ = self.lower_block(body);
        self.emit_goto(step_block);
        self.loops.pop();
        self.current = Some(step_block);
        let next = self.alloc_reg(self.reg_ty(counter));
        self.emit(BirInstr::Binary {
            dest: next,
            op: BinaryOp::Add,
            left: counter,
            right: one,
        });
        self.emit(BirInstr::Copy {
            dest: counter,
            source: next,
        });
        self.emit_goto(cond_block);
        self.current = Some(exit_block);
    }

    fn lower_for_c(
        &mut self,
        init: &HirStmt,
        condition: &HirExpr,
        step: &HirStmt,
        body: &HirBlock,
    ) {
        self.lower_stmt(init);
        let cond_block = self.new_block();
        let body_block = self.new_block();
        let step_block = self.new_block();
        let exit_block = self.new_block();
        self.emit_goto(cond_block);
        self.current = Some(cond_block);
        let condition = self.lower_expr(condition);
        if self.current.is_some() {
            self.terminate(BirTerminator::Branch {
                condition,
                then_block: body_block,
                else_block: exit_block,
            });
        }
        self.loops.push(LoopTargets {
            break_block: exit_block,
            continue_block: step_block,
        });
        self.current = Some(body_block);
        let _ = self.lower_block(body);
        self.emit_goto(step_block);
        self.loops.pop();
        self.current = Some(step_block);
        self.lower_stmt(step);
        self.emit_goto(cond_block);
        self.current = Some(exit_block);
    }

    fn lower_while(&mut self, condition: &HirExpr, body: &HirBlock) {
        let cond_block = self.new_block();
        let body_block = self.new_block();
        let exit_block = self.new_block();
        self.emit_goto(cond_block);
        self.current = Some(cond_block);
        let condition = self.lower_expr(condition);
        if self.current.is_some() {
            self.terminate(BirTerminator::Branch {
                condition,
                then_block: body_block,
                else_block: exit_block,
            });
        }
        self.loops.push(LoopTargets {
            break_block: exit_block,
            continue_block: cond_block,
        });
        self.current = Some(body_block);
        let _ = self.lower_block(body);
        self.emit_goto(cond_block);
        self.loops.pop();
        self.current = Some(exit_block);
    }

    fn lower_loop(&mut self, body: &HirBlock) {
        let body_block = self.new_block();
        let exit_block = self.new_block();
        self.emit_goto(body_block);
        self.current = Some(body_block);
        self.loops.push(LoopTargets {
            break_block: exit_block,
            continue_block: body_block,
        });
        let _ = self.lower_block(body);
        self.emit_goto(body_block);
        self.loops.pop();
        self.current = Some(exit_block);
    }
}
