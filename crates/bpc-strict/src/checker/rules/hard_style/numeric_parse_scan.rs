use super::numeric_parse::{NINE_DIGIT, ZERO_DIGIT};
use super::Context;
use bpc_parser::ast::{
    BinaryOp, Block, Expr, ExprKind, ItemKind, LetKeyword, Literal, Stmt, StmtKind, UnaryOp,
};
use std::collections::BTreeMap;

fn int_literal(expr: &Expr) -> Option<i128> {
    match &expr.kind {
        ExprKind::Literal(Literal::Int(text)) => {
            let cleaned = text.replace('_', "");
            cleaned.parse::<i128>().ok()
        }
        ExprKind::Unary {
            op: UnaryOp::Negate,
            operand,
        } => int_literal(operand).and_then(i128::checked_neg),
        ExprKind::Paren(inner) => int_literal(inner),
        ExprKind::Literal(Literal::Char(text)) => text.bytes().next().map(i128::from),
        _ => None,
    }
}

pub(super) fn constants(ctx: &Context<'_>) -> BTreeMap<String, i128> {
    let mut constants = BTreeMap::new();
    for item in ctx.program.items() {
        if let ItemKind::Global(Stmt {
            kind: StmtKind::Let(binding),
            ..
        }) = &item.kind
            && binding.keyword == LetKeyword::Const
            && let Some(init) = &binding.init
            && let Some(value) = int_literal(init)
        {
            constants.insert(binding.name.clone(), value);
        }
    }
    constants
}

pub(super) fn value_of(expr: &Expr, constants: &BTreeMap<String, i128>) -> Option<i128> {
    if let Some(value) = int_literal(expr) {
        return Some(value);
    }
    match &expr.kind {
        ExprKind::Identifier(name) => constants.get(name).copied(),
        ExprKind::Paren(inner) => value_of(inner, constants),
        _ => None,
    }
}

fn is_digit_bound(expr: &Expr, constants: &BTreeMap<String, i128>) -> bool {
    value_of(expr, constants).is_some_and(|value| value == ZERO_DIGIT || value == NINE_DIGIT)
}

pub(super) struct Scan<'a> {
    pub(super) constants: &'a BTreeMap<String, i128>,
}

impl Scan<'_> {
    fn expr_has_digit_test(&self, expr: &Expr) -> bool {
        match &expr.kind {
            ExprKind::Binary { op, left, right } => {
                let comparison = matches!(
                    op,
                    BinaryOp::Equal
                        | BinaryOp::NotEqual
                        | BinaryOp::Less
                        | BinaryOp::LessEqual
                        | BinaryOp::Greater
                        | BinaryOp::GreaterEqual
                );
                if comparison
                    && (is_digit_bound(left, self.constants)
                        || is_digit_bound(right, self.constants))
                {
                    return true;
                }
                if *op == BinaryOp::Subtract
                    && [left, right].iter().any(|side| {
                        matches!(
                            value_of(side, self.constants),
                            Some(ZERO_DIGIT | NINE_DIGIT)
                        )
                    })
                {
                    return true;
                }
                self.expr_has_digit_test(left) || self.expr_has_digit_test(right)
            }
            ExprKind::Paren(inner) | ExprKind::Unary { operand: inner, .. } => {
                self.expr_has_digit_test(inner)
            }
            ExprKind::Call { callee, .. } => match &callee.kind {
                ExprKind::Identifier(name) => {
                    let lower = name.to_ascii_lowercase();
                    lower.contains("digit") || lower.contains("parse_int")
                }
                _ => false,
            },
            _ => false,
        }
    }

    pub(super) fn block_is_numeric(&self, block: &Block) -> bool {
        block
            .statements
            .iter()
            .any(|statement| self.stmt_is_numeric(statement))
    }

    fn stmt_is_numeric(&self, statement: &Stmt) -> bool {
        match &statement.kind {
            StmtKind::Let(binding) => binding
                .init
                .as_ref()
                .is_some_and(|init| self.expr_is_numeric(init)),
            StmtKind::Expr(expr) => self.expr_is_numeric(expr),
            StmtKind::While { condition, body } => {
                self.expr_has_digit_test(condition) || self.block_is_numeric(body)
            }
            StmtKind::ForRange(for_range) => self.block_is_numeric(&for_range.body),
            StmtKind::ForC(for_c) => self.block_is_numeric(&for_c.body),
            StmtKind::Loop(body) => self.block_is_numeric(body),
        }
    }

    fn expr_is_numeric(&self, expr: &Expr) -> bool {
        if self.expr_has_digit_test(expr) {
            return true;
        }
        match &expr.kind {
            ExprKind::Binary { left, right, .. } => {
                self.expr_is_numeric(left) || self.expr_is_numeric(right)
            }
            ExprKind::Unary { operand, .. }
            | ExprKind::Paren(operand)
            | ExprKind::Try(operand)
            | ExprKind::Cast { operand, .. } => self.expr_is_numeric(operand),
            ExprKind::Member { object, .. } => self.expr_is_numeric(object),
            ExprKind::Call { callee, args } => {
                self.expr_is_numeric(callee) || args.iter().any(|arg| self.expr_is_numeric(arg))
            }
            ExprKind::Index { object, index } => {
                self.expr_is_numeric(object) || self.expr_is_numeric(index)
            }
            ExprKind::Array(elements) => elements.iter().any(|item| self.expr_is_numeric(item)),
            ExprKind::ArrayRepeat { element, .. } => self.expr_is_numeric(element),
            ExprKind::StructLiteral { fields, .. } => fields
                .iter()
                .any(|field| self.expr_is_numeric(&field.value)),
            ExprKind::If {
                condition,
                then_branch,
                else_branch,
            } => {
                self.expr_is_numeric(condition)
                    || self.block_is_numeric(then_branch)
                    || else_branch
                        .as_ref()
                        .is_some_and(|branch| self.expr_is_numeric(branch))
            }
            ExprKind::Match { scrutinee, arms } => {
                self.expr_is_numeric(scrutinee)
                    || arms.iter().any(|arm| self.expr_is_numeric(&arm.body))
            }
            ExprKind::Block(block) => self.block_is_numeric(block),
            ExprKind::Return(Some(value)) => self.expr_is_numeric(value),
            _ => false,
        }
    }
}
