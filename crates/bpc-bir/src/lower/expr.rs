use super::Lowerer;
use crate::ids::RegId;
use crate::ir::{BirInstr, BirTerminator, Projection};
use bpc_hir::{HirExpr, HirExprKind, HirFieldInit};
use bpc_parser::ast::{AssignOp, BinaryOp, UnaryOp};

impl Lowerer<'_> {
    pub fn lower_expr(&mut self, expr: &HirExpr) -> RegId {
        let dest = self.alloc_reg(expr.ty.clone());
        if self.lower_leaf(expr, dest) {
            return dest;
        }
        match &expr.kind {
            HirExprKind::Binary { op, left, right } => {
                self.lower_binary(*op, left, right, dest);
            }
            HirExprKind::Unary { op, operand } => {
                if matches!(op, UnaryOp::Reference | UnaryOp::MutableReference) {
                    let place = self.lower_place(operand);
                    self.emit(BirInstr::AddressOf { dest, place });
                } else if matches!(op, UnaryOp::Dereference) {
                    let place = self.lower_place(expr);
                    self.emit(BirInstr::Load { dest, place });
                } else {
                    let operand = self.lower_expr(operand);
                    self.emit(BirInstr::Unary {
                        dest,
                        op: *op,
                        operand,
                    });
                }
            }
            HirExprKind::Call { callee, args } => {
                let callee = self.lower_expr(callee);
                let args = args.iter().map(|arg| self.lower_expr(arg)).collect();
                self.emit(BirInstr::Call { dest, callee, args });
            }
            HirExprKind::Field { object, index, .. } => {
                self.lower_field_read(object, *index, expr.span, dest);
            }
            HirExprKind::Index {
                object,
                index,
                proven,
            } => self.lower_index_read(object, index, *proven, dest),
            HirExprKind::Slice(source) => self.lower_slice(source, dest),
            HirExprKind::Array(elements) => self.lower_array(elements, dest),
            HirExprKind::ArrayRepeat { element, count } => {
                self.lower_array_repeat(element, *count, dest);
            }
            HirExprKind::Struct { struct_id, fields } => {
                self.lower_struct(*struct_id, fields, dest);
            }
            HirExprKind::If {
                condition,
                then_block,
                else_branch,
            } => self.lower_if(condition, then_block, else_branch.as_deref(), dest),
            HirExprKind::Match { scrutinee, arms } => self.lower_match(scrutinee, arms, dest),
            HirExprKind::Block(block) => self.lower_block_expr(block, dest),
            HirExprKind::Assign { target, op, value } => {
                self.lower_assign(target, *op, value, dest);
            }
            HirExprKind::Return(value) => {
                let lowered = value.as_deref().map(|value| self.lower_expr(value));
                self.terminate(BirTerminator::Return(lowered));
            }
            HirExprKind::Break => self.lower_loop_jump(true, expr.span),
            HirExprKind::Continue => self.lower_loop_jump(false, expr.span),
            HirExprKind::Try(inner) => self.lower_try(inner, expr.span, dest),
            HirExprKind::Cast { operand, target } => {
                let operand = self.lower_expr(operand);
                self.emit(BirInstr::Cast {
                    dest,
                    operand,
                    target: target.clone(),
                });
            }
            HirExprKind::Range { .. } => self.lower_range(expr.span, dest),
            _ => {}
        }
        dest
    }

    fn lower_leaf(&mut self, expr: &HirExpr, dest: RegId) -> bool {
        match &expr.kind {
            HirExprKind::Literal(literal) => {
                let value = self.lower_literal(literal, expr.ty.clone());
                self.copy(dest, value);
            }
            HirExprKind::Local(local) => {
                let source = self.local_reg(*local);
                self.copy(dest, source);
            }
            HirExprKind::Global(global) => self.emit(BirInstr::LoadGlobal {
                dest,
                global: *global,
            }),
            HirExprKind::Function(function) => self.emit(BirInstr::FunctionRef {
                dest,
                function: *function,
            }),
            HirExprKind::EnumVariant { enum_id, variant } => self.emit(BirInstr::EnumVariant {
                dest,
                enum_id: *enum_id,
                variant: *variant,
                fields: Vec::new(),
            }),
            HirExprKind::EnumVariantPayload {
                enum_id,
                variant,
                fields,
            } => {
                let fields = fields.iter().map(|field| self.lower_expr(field)).collect();
                self.emit(BirInstr::EnumVariant {
                    dest,
                    enum_id: *enum_id,
                    variant: *variant,
                    fields,
                });
            }
            HirExprKind::Opaque { name, def } => self.emit(BirInstr::Opaque {
                dest,
                name: name.clone(),
                def: *def,
            }),
            _ => return false,
        }
        true
    }

    fn copy(&mut self, dest: RegId, source: RegId) {
        self.emit(BirInstr::Copy { dest, source });
    }

    fn lower_field_read(
        &mut self,
        object: &HirExpr,
        index: Option<u32>,
        span: bpc_diagnostics::ByteSpan,
        dest: RegId,
    ) {
        let field = self.resolve_field(index, span);
        let mut place = self.read_place(object);
        place.path.push(Projection::Field(field));
        self.emit(BirInstr::Load { dest, place });
    }

    fn lower_index_read(&mut self, object: &HirExpr, index: &HirExpr, proven: bool, dest: RegId) {
        let mut place = self.read_place(object);
        let index = self.lower_expr(index);
        place.path.push(Projection::Index { index, proven });
        self.emit(BirInstr::Load { dest, place });
    }

    fn lower_slice(&mut self, source: &HirExpr, dest: RegId) {
        let length = match &source.ty {
            bpc_typecheck::Ty::Array {
                length: Some(length),
                ..
            } => *length,
            _ => 0,
        };
        let place = self.read_place(source);
        self.emit(BirInstr::Slice {
            dest,
            place,
            length,
        });
    }

    fn lower_array(&mut self, elements: &[HirExpr], dest: RegId) {
        let elements = elements
            .iter()
            .map(|element| self.lower_expr(element))
            .collect();
        self.emit(BirInstr::Array { dest, elements });
    }

    fn lower_array_repeat(&mut self, element: &HirExpr, count: u64, dest: RegId) {
        let element = self.lower_expr(element);
        self.emit(BirInstr::ArrayRepeat {
            dest,
            element,
            count,
        });
    }

    fn lower_struct(&mut self, struct_id: bpc_hir::StructId, fields: &[HirFieldInit], dest: RegId) {
        let fields = fields
            .iter()
            .map(|field| (field.index, self.lower_expr(&field.value)))
            .collect();
        self.emit(BirInstr::Struct {
            dest,
            struct_id,
            fields,
        });
    }

    fn lower_try(&mut self, inner: &HirExpr, span: bpc_diagnostics::ByteSpan, dest: RegId) {
        let _ = self.lower_expr(inner);
        self.error(
            "E0603",
            "`try` is not supported by BIR lowering yet".to_owned(),
            span,
            "remove the `try` expression",
        );
        self.emit(BirInstr::Opaque {
            dest,
            name: "try".to_owned(),
            def: None,
        });
    }

    fn lower_range(&mut self, span: bpc_diagnostics::ByteSpan, dest: RegId) {
        self.error(
            "E0603",
            "range expressions are not values in BIR".to_owned(),
            span,
            "use a range only in a `for` loop",
        );
        self.emit(BirInstr::Opaque {
            dest,
            name: "range".to_owned(),
            def: None,
        });
    }

    fn lower_binary(&mut self, op: BinaryOp, left: &HirExpr, right: &HirExpr, dest: RegId) {
        if matches!(op, BinaryOp::LogicalAnd | BinaryOp::LogicalOr) {
            self.lower_short_circuit(op, left, right, dest);
            return;
        }
        let left = self.lower_expr(left);
        let right = self.lower_expr(right);
        self.emit(BirInstr::Binary {
            dest,
            op,
            left,
            right,
        });
    }

    fn lower_loop_jump(&mut self, is_break: bool, span: bpc_diagnostics::ByteSpan) {
        let target = self.loops.last().map(|target| {
            if is_break {
                target.break_block
            } else {
                target.continue_block
            }
        });
        if let Some(target) = target {
            self.terminate(BirTerminator::Goto(target));
        } else {
            let keyword = if is_break { "break" } else { "continue" };
            self.error(
                "E0604",
                format!("`{keyword}` appears outside a loop"),
                span,
                "move the statement inside a loop",
            );
            self.terminate(BirTerminator::Unreachable);
        }
    }

    fn lower_assign(&mut self, target: &HirExpr, op: AssignOp, value: &HirExpr, dest: RegId) {
        let place = self.lower_place(target);
        let value = self.lower_expr(value);
        let stored = if op == AssignOp::Assign {
            value
        } else {
            let old_ty = self.reg_ty(value);
            let old = self.alloc_reg(old_ty);
            self.emit(BirInstr::Load {
                dest: old,
                place: place.clone(),
            });
            let combined = self.alloc_reg(self.reg_ty(old));
            self.emit(BirInstr::AssignOp {
                dest: combined,
                op,
                left: old,
                right: value,
            });
            combined
        };
        self.emit(BirInstr::Store {
            place,
            value: stored,
        });
        self.copy(dest, stored);
    }
}
