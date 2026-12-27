use super::mono::{MResult, Mono, Subst};
use crate::ast::{Block, Expr, ExprKind, FieldInit, MatchArm, Pattern, SizeofOperand, TypeExpr};

impl Mono<'_> {
    pub(super) fn rewrite_expr(&mut self, expr: &Expr, subst: &Subst) -> MResult<Expr> {
        let span = expr.span;
        let named_arguments = expr.named_arguments.clone();
        let kind = match &expr.kind {
            ExprKind::Literal(literal) => ExprKind::Literal(literal.clone()),
            ExprKind::Identifier(name) => {
                if let Some(value) = subst.get(name).filter(|value| {
                    !value.is_empty() && value.chars().all(|ch| ch.is_ascii_digit())
                }) {
                    ExprKind::Literal(crate::ast::Literal::Int(value.clone()))
                } else {
                    ExprKind::Identifier(self.rewrite_turbofish(name, subst, span)?)
                }
            }
            ExprKind::Binary { op, left, right } => ExprKind::Binary {
                op: *op,
                left: Box::new(self.rewrite_expr(left, subst)?),
                right: Box::new(self.rewrite_expr(right, subst)?),
            },
            ExprKind::Unary { op, operand } => ExprKind::Unary {
                op: *op,
                operand: Box::new(self.rewrite_expr(operand, subst)?),
            },
            ExprKind::Call { callee, args } => ExprKind::Call {
                callee: Box::new(self.rewrite_expr(callee, subst)?),
                args: args
                    .iter()
                    .map(|arg| self.rewrite_expr(arg, subst))
                    .collect::<MResult<Vec<_>>>()?,
            },
            ExprKind::Member { object, name } => ExprKind::Member {
                object: Box::new(self.rewrite_expr(object, subst)?),
                name: name.clone(),
            },
            ExprKind::Index { object, index } => ExprKind::Index {
                object: Box::new(self.rewrite_expr(object, subst)?),
                index: Box::new(self.rewrite_expr(index, subst)?),
            },
            ExprKind::Array(elements) => ExprKind::Array(
                elements
                    .iter()
                    .map(|element| self.rewrite_expr(element, subst))
                    .collect::<MResult<Vec<_>>>()?,
            ),
            ExprKind::ArrayRepeat { element, count } => ExprKind::ArrayRepeat {
                element: Box::new(self.rewrite_expr(element, subst)?),
                count: *count,
            },
            ExprKind::StructLiteral { name, fields } => {
                self.rewrite_struct_literal(name, fields, subst, span)?
            }
            ExprKind::If {
                condition,
                then_branch,
                else_branch,
            } => self.rewrite_if(condition, then_branch, else_branch.as_deref(), subst)?,
            ExprKind::Match { scrutinee, arms } => ExprKind::Match {
                scrutinee: Box::new(self.rewrite_expr(scrutinee, subst)?),
                arms: arms
                    .iter()
                    .map(|arm| self.rewrite_arm(arm, subst))
                    .collect::<MResult<Vec<_>>>()?,
            },
            ExprKind::Block(block) => ExprKind::Block(self.rewrite_block(block, subst)?),
            ExprKind::Range {
                start,
                end,
                inclusive,
            } => ExprKind::Range {
                start: self.rewrite_opt_expr(start.as_deref(), subst)?,
                end: self.rewrite_opt_expr(end.as_deref(), subst)?,
                inclusive: *inclusive,
            },
            ExprKind::Assign { target, op, value } => ExprKind::Assign {
                target: Box::new(self.rewrite_expr(target, subst)?),
                op: *op,
                value: Box::new(self.rewrite_expr(value, subst)?),
            },
            ExprKind::Return(value) => {
                ExprKind::Return(self.rewrite_opt_expr(value.as_deref(), subst)?)
            }
            ExprKind::Break => ExprKind::Break,
            ExprKind::Continue => ExprKind::Continue,
            ExprKind::Try(inner) => ExprKind::Try(Box::new(self.rewrite_expr(inner, subst)?)),
            ExprKind::Sizeof(operand) => {
                ExprKind::Sizeof(self.rewrite_sizeof(operand, subst, span)?)
            }
            ExprKind::Alignof(operand) => {
                ExprKind::Alignof(self.rewrite_sizeof(operand, subst, span)?)
            }
            ExprKind::Cast { operand, target } => ExprKind::Cast {
                operand: Box::new(self.rewrite_expr(operand, subst)?),
                target: self.rewrite_type(target, subst, span)?,
            },
            ExprKind::Paren(inner) => ExprKind::Paren(Box::new(self.rewrite_expr(inner, subst)?)),
        };
        Ok(Expr::new(kind, span).with_named_arguments(named_arguments))
    }

    fn rewrite_struct_literal(
        &mut self,
        name: &str,
        fields: &[FieldInit],
        subst: &Subst,
        span: bpc_diagnostics::ByteSpan,
    ) -> MResult<ExprKind> {
        Ok(ExprKind::StructLiteral {
            name: self.rewrite_turbofish(name, subst, span)?,
            fields: fields
                .iter()
                .map(|field| {
                    Ok(FieldInit {
                        name: field.name.clone(),
                        value: self.rewrite_expr(&field.value, subst)?,
                    })
                })
                .collect::<MResult<Vec<_>>>()?,
        })
    }

    fn rewrite_if(
        &mut self,
        condition: &Expr,
        then_branch: &Block,
        else_branch: Option<&Expr>,
        subst: &Subst,
    ) -> MResult<ExprKind> {
        let rewritten = else_branch
            .map(|branch| self.rewrite_expr(branch, subst).map(Box::new))
            .transpose()?;
        Ok(ExprKind::If {
            condition: Box::new(self.rewrite_expr(condition, subst)?),
            then_branch: self.rewrite_block(then_branch, subst)?,
            else_branch: rewritten,
        })
    }

    fn rewrite_opt_expr(
        &mut self,
        expr: Option<&Expr>,
        subst: &Subst,
    ) -> MResult<Option<Box<Expr>>> {
        expr.map(|inner| self.rewrite_expr(inner, subst).map(Box::new))
            .transpose()
    }

    fn rewrite_arm(&mut self, arm: &MatchArm, subst: &Subst) -> MResult<MatchArm> {
        let guard = match &arm.guard {
            Some(guard) => Some(self.rewrite_expr(guard, subst)?),
            None => None,
        };
        Ok(MatchArm {
            pattern: self.rewrite_pattern(&arm.pattern, subst, arm.span)?,
            guard,
            body: self.rewrite_expr(&arm.body, subst)?,
            span: arm.span,
        })
    }

    fn rewrite_pattern(
        &mut self,
        pattern: &Pattern,
        subst: &Subst,
        span: bpc_diagnostics::ByteSpan,
    ) -> MResult<Pattern> {
        match pattern {
            Pattern::Wildcard | Pattern::Identifier(_) | Pattern::Literal(_) => Ok(pattern.clone()),
            Pattern::Path(segments) => {
                Ok(Pattern::Path(self.rewrite_segments(segments, subst, span)?))
            }
            Pattern::Variant { path, fields } => Ok(Pattern::Variant {
                path: self.rewrite_segments(path, subst, span)?,
                fields: fields
                    .iter()
                    .map(|field| self.rewrite_pattern(field, subst, span))
                    .collect::<MResult<Vec<_>>>()?,
            }),
        }
    }

    fn rewrite_segments(
        &mut self,
        segments: &[String],
        subst: &Subst,
        span: bpc_diagnostics::ByteSpan,
    ) -> MResult<Vec<String>> {
        let mut rewritten = Vec::with_capacity(segments.len());
        for (index, segment) in segments.iter().enumerate() {
            if index == 0 {
                rewritten.push(self.rewrite_turbofish(segment, subst, span)?);
            } else {
                rewritten.push(segment.clone());
            }
        }
        Ok(rewritten)
    }

    fn rewrite_sizeof(
        &mut self,
        operand: &SizeofOperand,
        subst: &Subst,
        span: bpc_diagnostics::ByteSpan,
    ) -> MResult<SizeofOperand> {
        match operand {
            SizeofOperand::Type(ty) => Ok(SizeofOperand::Type(self.rewrite_type(ty, subst, span)?)),
            SizeofOperand::Expr(expr) => {
                if let ExprKind::Identifier(name) = &expr.kind
                    && let Some(replacement) = subst.get(name)
                    && let Some(parsed) = TypeExpr::parse_text(replacement)
                {
                    return Ok(SizeofOperand::Type(self.rewrite_type(
                        &parsed,
                        &Subst::new(),
                        span,
                    )?));
                }
                Ok(SizeofOperand::Expr(Box::new(
                    self.rewrite_expr(expr, subst)?,
                )))
            }
        }
    }
}
