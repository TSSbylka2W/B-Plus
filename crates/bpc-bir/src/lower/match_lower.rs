use super::Lowerer;
use crate::ids::RegId;
use crate::ir::{BirConst, BirInstr, BirTerminator, Place, PlaceRoot, Projection};
use bpc_hir::{HirArm, HirExpr, HirPattern, LocalId};
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::Ty;

struct PatternBinding {
    local: LocalId,
    path: Vec<Projection>,
}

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
            let (condition, bindings) = self.lower_pattern(&arm.pattern, scrutinee_reg);
            self.terminate(BirTerminator::Branch {
                condition,
                then_block: guard_block,
                else_block: next_block,
            });
            self.current = Some(guard_block);
            self.emit_bindings(scrutinee_reg, bindings);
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

    fn emit_bindings(&mut self, scrutinee: RegId, bindings: Vec<PatternBinding>) {
        for binding in bindings {
            let local = self.local_reg(binding.local);
            if binding.path.is_empty() {
                self.emit(BirInstr::Copy {
                    dest: local,
                    source: scrutinee,
                });
            } else {
                self.emit(BirInstr::Load {
                    dest: local,
                    place: Place {
                        root: PlaceRoot::Reg(scrutinee),
                        path: binding.path,
                    },
                });
            }
        }
    }

    fn lower_pattern(
        &mut self,
        pattern: &HirPattern,
        scrutinee: RegId,
    ) -> (RegId, Vec<PatternBinding>) {
        let mut bindings = Vec::new();
        let mut conditions = Vec::new();
        self.collect_pattern(
            pattern,
            scrutinee,
            &mut Vec::new(),
            &mut bindings,
            &mut conditions,
        );
        let condition = self.combine_conditions(conditions);
        (condition, bindings)
    }

    fn combine_conditions(&mut self, conditions: Vec<RegId>) -> RegId {
        let mut iter = conditions.into_iter();
        let Some(mut acc) = iter.next() else {
            return self.emit_const(BirConst::Bool(true), Ty::Bool);
        };
        for next in iter {
            let dest = self.alloc_reg(Ty::Bool);
            self.emit(BirInstr::Binary {
                dest,
                op: BinaryOp::LogicalAnd,
                left: acc,
                right: next,
            });
            acc = dest;
        }
        acc
    }

    fn collect_pattern(
        &mut self,
        pattern: &HirPattern,
        root: RegId,
        path: &mut Vec<Projection>,
        bindings: &mut Vec<PatternBinding>,
        conditions: &mut Vec<RegId>,
    ) {
        match pattern {
            HirPattern::Wildcard => {}
            HirPattern::Binding(local) => bindings.push(PatternBinding {
                local: *local,
                path: path.clone(),
            }),
            HirPattern::Literal(literal) => {
                let value = self.pattern_value(root, path);
                let ty = self.reg_ty(value);
                let constant = self.lower_literal(literal, ty);
                let condition = self.alloc_reg(Ty::Bool);
                self.emit(BirInstr::Binary {
                    dest: condition,
                    op: BinaryOp::Equal,
                    left: value,
                    right: constant,
                });
                conditions.push(condition);
            }
            HirPattern::EnumVariant { variant, .. } => {
                let value = self.pattern_value(root, path);
                let condition = self.emit_tag_check(value, *variant);
                conditions.push(condition);
            }
            HirPattern::EnumVariantPayload {
                variant, fields, ..
            } => {
                let value = self.pattern_value(root, path);
                let condition = self.emit_tag_check(value, *variant);
                conditions.push(condition);
                for (index, field) in fields.iter().enumerate() {
                    let field_index = u32::try_from(index).unwrap_or(u32::MAX);
                    path.push(Projection::EnumField {
                        variant: *variant,
                        field: field_index,
                    });
                    self.collect_pattern(field, root, path, bindings, conditions);
                    path.pop();
                }
            }
        }
    }

    fn emit_tag_check(&mut self, value: RegId, variant: u32) -> RegId {
        let tag_ty = Ty::Int(bpc_typecheck::IntKind::U32);
        let tag = self.alloc_reg(tag_ty.clone());
        self.emit(BirInstr::EnumTag { dest: tag, value });
        let constant = self.emit_const(BirConst::Int(u128::from(variant)), tag_ty);
        let condition = self.alloc_reg(Ty::Bool);
        self.emit(BirInstr::Binary {
            dest: condition,
            op: BinaryOp::Equal,
            left: tag,
            right: constant,
        });
        condition
    }

    fn pattern_value(&mut self, root: RegId, path: &[Projection]) -> RegId {
        if path.is_empty() {
            return root;
        }
        let ty = self.pattern_path_type(self.reg_ty(root), path);
        let dest = self.alloc_reg(ty);
        self.emit(BirInstr::Load {
            dest,
            place: Place {
                root: PlaceRoot::Reg(root),
                path: path.to_vec(),
            },
        });
        dest
    }

    fn pattern_path_type(&self, mut ty: Ty, path: &[Projection]) -> Ty {
        for projection in path {
            let Projection::EnumField { variant, field } = projection else {
                return Ty::Any;
            };
            let Ty::Named(def) = ty else {
                return Ty::Any;
            };
            let Some(layout) = self.hir.layouts.enum_field(def, *variant, *field) else {
                return Ty::Any;
            };
            ty = layout.ty.clone();
        }
        ty
    }
}
