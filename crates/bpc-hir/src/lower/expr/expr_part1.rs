use super::{
    BinaryOp, Binding, BuiltinFunction, ByteSpan, Expr, ExprKind, HirExpr, HirExprKind,
    HirFunctionKind, HirLiteral, Lowerer, SizeofOperand, Ty, UnaryOp,
};
impl Lowerer<'_> {
    pub fn lower_expr(&mut self, expr: &Expr) -> HirExpr {
        let ty = self.ty_of_expr(expr);
        let kind = self.lower_expr_kind(expr);
        if let Some(coerced) = self.checked.coerced_type(expr.span).cloned() {
            let source = Box::new(HirExpr::new(kind, ty, expr.span));
            return HirExpr::new(HirExprKind::Slice(source), coerced, expr.span);
        }
        HirExpr::new(kind, ty, expr.span)
    }

    fn lower_expr_kind(&mut self, expr: &Expr) -> HirExprKind {
        match &expr.kind {
            ExprKind::Literal(literal) => {
                HirExprKind::Literal(self.lower_literal(literal, expr.span))
            }
            ExprKind::Identifier(name) => self.lower_identifier(name, expr.span),
            ExprKind::Binary { op, left, right } => {
                if self.ty_of_expr(left) == Ty::String
                    && let Some(kind) = self.lower_string_binary(*op, left, right, expr.span)
                {
                    return kind;
                }
                HirExprKind::Binary {
                    op: *op,
                    left: Box::new(self.lower_expr(left)),
                    right: Box::new(self.lower_expr(right)),
                }
            }
            ExprKind::Unary { op, operand } => HirExprKind::Unary {
                op: *op,
                operand: Box::new(self.lower_expr(operand)),
            },
            ExprKind::Call { callee, args } => self.lower_call(callee, args, expr.span),
            ExprKind::Member { object, name } => self.lower_member(object, name, expr.span),
            ExprKind::Index { object, index } => {
                let proven = self.proven_indices.contains(&expr.span);
                let (_, object) = self.auto_deref_refs(object);
                HirExprKind::Index {
                    object: Box::new(object),
                    index: Box::new(self.lower_expr(index)),
                    proven,
                }
            }
            ExprKind::Array(elements) => HirExprKind::Array(
                elements
                    .iter()
                    .map(|element| self.lower_expr(element))
                    .collect(),
            ),
            ExprKind::ArrayRepeat { element, count } => HirExprKind::ArrayRepeat {
                element: Box::new(self.lower_expr(element)),
                count: *count,
            },
            ExprKind::StructLiteral { name, fields } => {
                self.lower_struct_literal(name, fields, expr.span)
            }
            ExprKind::If {
                condition,
                then_branch,
                else_branch,
            } => HirExprKind::If {
                condition: Box::new(self.lower_expr(condition)),
                then_block: self.lower_block(then_branch),
                else_branch: else_branch
                    .as_ref()
                    .map(|branch| Box::new(self.lower_expr(branch))),
            },
            ExprKind::Match { scrutinee, arms } => self.lower_match(scrutinee, arms),
            ExprKind::Block(block) => HirExprKind::Block(self.lower_block(block)),
            ExprKind::Range {
                start,
                end,
                inclusive,
            } => HirExprKind::Range {
                start: start.as_ref().map(|expr| Box::new(self.lower_expr(expr))),
                end: end.as_ref().map(|expr| Box::new(self.lower_expr(expr))),
                inclusive: *inclusive,
            },
            ExprKind::Assign { target, op, value } => HirExprKind::Assign {
                target: Box::new(self.lower_expr(target)),
                op: *op,
                value: Box::new(self.lower_expr(value)),
            },
            ExprKind::Return(value) => {
                HirExprKind::Return(value.as_ref().map(|value| Box::new(self.lower_expr(value))))
            }
            ExprKind::Break => HirExprKind::Break,
            ExprKind::Continue => HirExprKind::Continue,
            ExprKind::Try(inner) => HirExprKind::Try(Box::new(self.lower_expr(inner))),
            ExprKind::Paren(inner) => self.lower_expr(inner).kind,
            ExprKind::Cast { operand, .. } => HirExprKind::Cast {
                operand: Box::new(self.lower_expr(operand)),
                target: self.ty_of_expr(expr),
            },
            ExprKind::Sizeof(operand) => self.lower_sizeof(operand, false),
            ExprKind::Alignof(operand) => self.lower_sizeof(operand, true),
        }
    }

    fn lower_string_binary(
        &mut self,
        op: BinaryOp,
        left: &Expr,
        right: &Expr,
        span: ByteSpan,
    ) -> Option<HirExprKind> {
        match op {
            BinaryOp::Add => {
                let id = self.builtin_function(BuiltinFunction::StrConcat)?;
                let callee = Box::new(Self::builtin_ref(id, Ty::String, span));
                let args = vec![self.lower_expr(left), self.lower_expr(right)];
                Some(HirExprKind::Call { callee, args })
            }
            BinaryOp::Equal | BinaryOp::NotEqual => {
                let id = self.builtin_function(BuiltinFunction::Strcmp)?;
                let callee = Box::new(Self::builtin_ref(
                    id,
                    Ty::Int(bpc_typecheck::IntKind::I64),
                    span,
                ));
                let args = vec![self.lower_expr(left), self.lower_expr(right)];
                let call = HirExpr::new(
                    HirExprKind::Call { callee, args },
                    Ty::Int(bpc_typecheck::IntKind::I64),
                    span,
                );
                let zero = HirExpr::new(
                    HirExprKind::Literal(HirLiteral::Int {
                        value: 0,
                        text: "0".to_owned(),
                    }),
                    Ty::Int(bpc_typecheck::IntKind::I64),
                    span,
                );
                Some(HirExprKind::Binary {
                    op,
                    left: Box::new(call),
                    right: Box::new(zero),
                })
            }
            _ => None,
        }
    }

    fn builtin_function(&self, kind: BuiltinFunction) -> Option<crate::ids::FunctionId> {
        self.functions
            .iter()
            .find(|function| function.kind == HirFunctionKind::Builtin(kind))
            .map(|function| function.id)
    }

    fn builtin_ref(id: crate::ids::FunctionId, ret: Ty, span: ByteSpan) -> HirExpr {
        let callee_ty = Ty::Fn {
            params: vec![Ty::String, Ty::String],
            ret: Box::new(ret),
        };
        HirExpr::new(HirExprKind::Function(id), callee_ty, span)
    }

    fn lower_sizeof(&self, operand: &SizeofOperand, alignment: bool) -> HirExprKind {
        let ty = match operand {
            SizeofOperand::Type(target) => self.resolve_type(target),
            SizeofOperand::Expr(inner) => self.sizeof_operand_type(inner),
        };
        let layouts = self.checked.layouts();
        let value = if alignment {
            layouts.align_of(&ty)
        } else {
            layouts.size_of(&ty)
        };
        HirExprKind::Literal(HirLiteral::Int {
            value: u128::from(value),
            text: value.to_string(),
        })
    }

    fn sizeof_operand_type(&self, expr: &Expr) -> Ty {
        if let ExprKind::Identifier(name) = &expr.kind
            && self.lookup_binding(name).is_none()
            && let Some(def) = self
                .references
                .get(&expr.span)
                .copied()
                .or_else(|| self.resolution.lookup_from_root(name))
            && (self.struct_ids.contains_key(&def) || self.enum_ids.contains_key(&def))
        {
            return Ty::Named(def);
        }
        self.ty_of_expr(expr)
    }

    fn lower_call(&mut self, callee: &Expr, args: &[Expr], span: ByteSpan) -> HirExprKind {
        if let Some(kind) = self.lower_enum_constructor(callee, args) {
            return kind;
        }
        if let Some(kind) = self.lower_scan_call(callee, args) {
            return kind;
        }
        if self.is_len_builtin(callee)
            && args.len() == 1
            && let Ty::Array {
                length: Some(length),
                ..
            } = self.ty_of_expr(&args[0])
        {
            return HirExprKind::Literal(HirLiteral::Int {
                value: u128::from(length),
                text: length.to_string(),
            });
        }
        let mut lowered: Vec<HirExpr> = args.iter().map(|arg| self.lower_expr(arg)).collect();
        if let Some(order) = self.checked.named_call_order(span)
            && order.len() == lowered.len()
        {
            let mut reordered = Vec::with_capacity(lowered.len());
            for index in order {
                if let Some(argument) = lowered.get(*index).cloned() {
                    reordered.push(argument);
                }
            }
            if reordered.len() == lowered.len() {
                lowered = reordered;
            }
        }
        HirExprKind::Call {
            callee: Box::new(self.lower_expr(callee)),
            args: lowered,
        }
    }

    fn lower_enum_constructor(&mut self, callee: &Expr, args: &[Expr]) -> Option<HirExprKind> {
        let ExprKind::Member { object, name } = &callee.kind else {
            return None;
        };
        let ExprKind::Identifier(base) = &object.kind else {
            return None;
        };
        let def = self.resolution.lookup_from_root(base)?;
        let enum_id = self.enum_ids.get(&def).copied()?;
        let variant = self.enum_variant_index(enum_id, name)?;
        let fields = args.iter().map(|arg| self.lower_expr(arg)).collect();
        Some(HirExprKind::EnumVariantPayload {
            enum_id,
            variant,
            fields,
        })
    }

    fn is_len_builtin(&self, callee: &Expr) -> bool {
        let ExprKind::Identifier(name) = &callee.kind else {
            return false;
        };
        if name != "len" || self.lookup_binding(name).is_some() {
            return false;
        }
        let def = self
            .references
            .get(&callee.span)
            .copied()
            .or_else(|| self.resolution.lookup_from_root(name));
        let Some(def) = def else {
            return false;
        };
        self.function_ids
            .get(&def)
            .and_then(|id| self.functions.get(id.index()))
            .is_some_and(|function| function.kind == HirFunctionKind::Builtin(BuiltinFunction::Len))
    }
}
mod expr_part1_impl2;
