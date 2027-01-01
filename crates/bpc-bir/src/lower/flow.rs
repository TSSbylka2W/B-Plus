use super::Lowerer;
use crate::ids::RegId;
use crate::ir::{BirConst, BirInstr, BirTerminator};
use bpc_hir::{HirBlock, HirExpr, HirExprKind};
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::Ty;

impl Lowerer<'_> {
    pub fn lower_short_circuit(
        &mut self,
        op: BinaryOp,
        left: &HirExpr,
        right: &HirExpr,
        dest: RegId,
    ) {
        let left = self.lower_expr(left);
        let rhs_block = self.new_block();
        let short_block = self.new_block();
        let merge_block = self.new_block();
        let (short_target, rhs_target) = if op == BinaryOp::LogicalAnd {
            (short_block, rhs_block)
        } else {
            (rhs_block, short_block)
        };
        self.terminate(BirTerminator::Branch {
            condition: left,
            then_block: rhs_target,
            else_block: short_target,
        });
        self.current = Some(rhs_block);
        let right = self.lower_expr(right);
        if self.current.is_some() {
            self.emit(BirInstr::Copy {
                dest,
                source: right,
            });
            self.terminate(BirTerminator::Goto(merge_block));
        }
        self.current = Some(short_block);
        let constant = self.emit_const(BirConst::Bool(op == BinaryOp::LogicalOr), Ty::Bool);
        self.emit(BirInstr::Copy {
            dest,
            source: constant,
        });
        self.terminate(BirTerminator::Goto(merge_block));
        self.current = Some(merge_block);
    }

    pub fn lower_condition(
        &mut self,
        condition: &HirExpr,
        then_block: crate::BlockId,
        else_block: crate::BlockId,
    ) {
        if let HirExprKind::Binary { op, left, right } = &condition.kind
            && matches!(op, BinaryOp::LogicalAnd | BinaryOp::LogicalOr)
        {
            let value = self.lower_expr(left);
            if self.current.is_none() {
                return;
            }
            let right_block = self.new_block();
            let (then_target, else_target) = if *op == BinaryOp::LogicalAnd {
                (right_block, else_block)
            } else {
                (then_block, right_block)
            };
            self.terminate(BirTerminator::Branch {
                condition: value,
                then_block: then_target,
                else_block: else_target,
            });
            self.current = Some(right_block);
            self.lower_condition(right, then_block, else_block);
            return;
        }
        let value = self.lower_expr(condition);
        if self.current.is_some() {
            self.terminate(BirTerminator::Branch {
                condition: value,
                then_block,
                else_block,
            });
        }
    }

    pub fn lower_if(
        &mut self,
        condition: &HirExpr,
        then_block: &HirBlock,
        else_branch: Option<&HirExpr>,
        dest: RegId,
    ) {
        let then_target = self.new_block();
        let else_target = self.new_block();
        let merge = self.new_block();
        self.lower_condition(condition, then_target, else_target);
        self.current = Some(then_target);
        let value = self.lower_block(then_block);
        self.finish_branch(dest, value, merge);
        self.current = Some(else_target);
        let value = else_branch.map(|branch| self.lower_expr(branch));
        self.finish_branch(dest, value, merge);
        self.current = Some(merge);
    }

    pub fn finish_branch(&mut self, dest: RegId, value: Option<RegId>, merge: crate::BlockId) {
        if self.current.is_some() {
            if let Some(value) = value {
                self.emit(BirInstr::Copy {
                    dest,
                    source: value,
                });
            }
            self.terminate(BirTerminator::Goto(merge));
        }
    }

    pub fn lower_block(&mut self, block: &HirBlock) -> Option<RegId> {
        let mut last = None;
        for statement in &block.statements {
            self.current_span = statement.span;
            if let bpc_hir::HirStmtKind::Expr(expr) = &statement.kind {
                last = Some(self.lower_expr(expr));
            } else {
                self.lower_stmt(statement);
                last = None;
            }
        }
        last
    }

    pub fn lower_block_expr(&mut self, block: &HirBlock, dest: RegId) {
        if let Some(value) = self.lower_block(block)
            && self.current.is_some()
        {
            self.emit(BirInstr::Copy {
                dest,
                source: value,
            });
        }
    }
}
