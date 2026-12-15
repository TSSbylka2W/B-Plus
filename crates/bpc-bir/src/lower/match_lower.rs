use super::Lowerer;
use crate::ids::RegId;
use crate::ir::{BirConst, BirInstr, BirTerminator};
use bpc_hir::{HirArm, HirExpr, HirPattern, LocalId};
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::Ty;

impl Lowerer<'_> {
    pub fn lower_match(&mut self, scrutinee: &HirExpr, arms: &[HirArm], dest: RegId) {
        let scrutinee_reg = self.lower_expr(scrutinee);
        let merge = self.new_block();
        for arm in arms {
            if self.current.is_none() {
                let fresh = self.new_block();
                self.current = Some(fresh);
            }
            let guard_block = self.new_block();
            let body_block = self.new_block();
            let next_block = self.new_block();
            let (condition, binding) = self.lower_pattern(&arm.pattern, scrutinee_reg);
            self.terminate(BirTerminator::Branch {
                condition,
                then_block: guard_block,
                else_block: next_block,
            });
            self.current = Some(guard_block);
            if let Some(binding) = binding {
                let local = self.local_reg(binding);
                self.emit(BirInstr::Copy {
                    dest: local,
                    source: scrutinee_reg,
                });
            }
            if let Some(guard) = &arm.guard {
                let guard = self.lower_expr(guard);
                self.terminate(BirTerminator::Branch {
                    condition: guard,
                    then_block: body_block,
                    else_block: next_block,
                });
            } else {
                self.terminate(BirTerminator::Goto(body_block));
            }
            self.current = Some(body_block);
            let value = self.lower_expr(&arm.body);
            self.finish_branch(dest, Some(value), merge);
            self.current = Some(next_block);
        }
        self.emit_goto(merge);
        self.current = Some(merge);
    }

    fn lower_pattern(
        &mut self,
        pattern: &HirPattern,
        scrutinee: RegId,
    ) -> (RegId, Option<LocalId>) {
        match pattern {
            HirPattern::Wildcard => {
                let condition = self.emit_const(BirConst::Bool(true), Ty::Bool);
                (condition, None)
            }
            HirPattern::Binding(local) => {
                let condition = self.emit_const(BirConst::Bool(true), Ty::Bool);
                (condition, Some(*local))
            }
            HirPattern::Literal(literal) => {
                let ty = self.reg_ty(scrutinee);
                let constant = self.lower_literal(literal, ty);
                let condition = self.alloc_reg(Ty::Bool);
                self.emit(BirInstr::Binary {
                    dest: condition,
                    op: BinaryOp::Equal,
                    left: scrutinee,
                    right: constant,
                });
                (condition, None)
            }
            HirPattern::EnumVariant { variant, .. } => {
                let tag_ty = Ty::Int(bpc_typecheck::IntKind::U32);
                let tag = self.alloc_reg(tag_ty.clone());
                self.emit(BirInstr::EnumTag {
                    dest: tag,
                    value: scrutinee,
                });
                let constant = self.emit_const(BirConst::Int(u128::from(*variant)), tag_ty);
                let condition = self.alloc_reg(Ty::Bool);
                self.emit(BirInstr::Binary {
                    dest: condition,
                    op: BinaryOp::Equal,
                    left: tag,
                    right: constant,
                });
                (condition, None)
            }
        }
    }
}
