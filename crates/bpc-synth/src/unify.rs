use crate::ast::{binary, call, unary};
use bpc_parser::ast::{Block, Expr, ExprKind, FieldInit, MatchArm, SizeofOperand, Stmt, StmtKind};
use std::collections::BTreeMap;

pub fn substitute(expr: &Expr, bindings: &BTreeMap<String, Expr>) -> Expr {
    if bindings.is_empty() {
        return expr.clone();
    }
    let kind = match &expr.kind {
        ExprKind::Identifier(name) => {
            return bindings.get(name).cloned().unwrap_or_else(|| expr.clone());
        }
        ExprKind::Literal(_) | ExprKind::Break | ExprKind::Continue => return expr.clone(),
        ExprKind::Binary { op, left, right } => {
            binary(*op, substitute(left, bindings), substitute(right, bindings)).kind
        }
        ExprKind::Unary { op, operand } => unary(*op, substitute(operand, bindings)).kind,
        ExprKind::Call { callee, args } => {
            call(
                substitute(callee, bindings),
                args.iter().map(|arg| substitute(arg, bindings)).collect(),
            )
            .kind
        }
        ExprKind::Member { object, name } => ExprKind::Member {
            object: Box::new(substitute(object, bindings)),
            name: name.clone(),
        },
        ExprKind::Index { object, index } => ExprKind::Index {
            object: Box::new(substitute(object, bindings)),
            index: Box::new(substitute(index, bindings)),
        },
        ExprKind::Array(items) => ExprKind::Array(
            items
                .iter()
                .map(|item| substitute(item, bindings))
                .collect(),
        ),
        ExprKind::ArrayRepeat { element, count } => ExprKind::ArrayRepeat {
            element: Box::new(substitute(element, bindings)),
            count: *count,
        },
        ExprKind::StructLiteral { name, fields } => ExprKind::StructLiteral {
            name: name.clone(),
            fields: fields
                .iter()
                .map(|field| FieldInit {
                    name: field.name.clone(),
                    value: substitute(&field.value, bindings),
                })
                .collect(),
        },
        ExprKind::If {
            condition,
            then_branch,
            else_branch,
        } => ExprKind::If {
            condition: Box::new(substitute(condition, bindings)),
            then_branch: substitute_block(then_branch, bindings),
            else_branch: else_branch
                .as_ref()
                .map(|branch| Box::new(substitute(branch, bindings))),
        },
        ExprKind::Match { scrutinee, arms } => substitute_match(scrutinee, arms, bindings),
        ExprKind::Block(block) => ExprKind::Block(substitute_block(block, bindings)),
        ExprKind::Range {
            start,
            end,
            inclusive,
        } => substitute_range(start.as_deref(), end.as_deref(), *inclusive, bindings),
        ExprKind::Assign { target, op, value } => ExprKind::Assign {
            target: Box::new(substitute(target, bindings)),
            op: *op,
            value: Box::new(substitute(value, bindings)),
        },
        ExprKind::Return(value) => ExprKind::Return(
            value
                .as_ref()
                .map(|item| Box::new(substitute(item, bindings))),
        ),
        ExprKind::Try(inner) => ExprKind::Try(Box::new(substitute(inner, bindings))),
        ExprKind::Sizeof(operand) => ExprKind::Sizeof(substitute_sizeof(operand, bindings)),
        ExprKind::Alignof(operand) => ExprKind::Alignof(substitute_sizeof(operand, bindings)),
        ExprKind::Cast { operand, target } => ExprKind::Cast {
            operand: Box::new(substitute(operand, bindings)),
            target: target.clone(),
        },
        ExprKind::Paren(inner) => ExprKind::Paren(Box::new(substitute(inner, bindings))),
    };
    Expr::new(kind, expr.span)
}

fn substitute_match(
    scrutinee: &Expr,
    arms: &[MatchArm],
    bindings: &BTreeMap<String, Expr>,
) -> ExprKind {
    ExprKind::Match {
        scrutinee: Box::new(substitute(scrutinee, bindings)),
        arms: arms
            .iter()
            .map(|arm| MatchArm {
                pattern: arm.pattern.clone(),
                guard: arm.guard.as_ref().map(|guard| substitute(guard, bindings)),
                body: substitute(&arm.body, bindings),
                span: arm.span,
            })
            .collect(),
    }
}

fn substitute_range(
    start: Option<&Expr>,
    end: Option<&Expr>,
    inclusive: bool,
    bindings: &BTreeMap<String, Expr>,
) -> ExprKind {
    ExprKind::Range {
        start: start.map(|item| Box::new(substitute(item, bindings))),
        end: end.map(|item| Box::new(substitute(item, bindings))),
        inclusive,
    }
}

fn substitute_sizeof(operand: &SizeofOperand, bindings: &BTreeMap<String, Expr>) -> SizeofOperand {
    match operand {
        SizeofOperand::Type(ty) => SizeofOperand::Type(ty.clone()),
        SizeofOperand::Expr(expr) => SizeofOperand::Expr(Box::new(substitute(expr, bindings))),
    }
}

fn substitute_block(block: &Block, bindings: &BTreeMap<String, Expr>) -> Block {
    Block {
        statements: block
            .statements
            .iter()
            .map(|stmt| substitute_stmt(stmt, bindings))
            .collect(),
        span: block.span,
    }
}

fn substitute_stmt(stmt: &Stmt, bindings: &BTreeMap<String, Expr>) -> Stmt {
    let kind = match &stmt.kind {
        StmtKind::Let(let_stmt) => {
            let mut let_stmt = let_stmt.clone();
            let_stmt.init = let_stmt
                .init
                .as_ref()
                .map(|init| substitute(init, bindings));
            StmtKind::Let(let_stmt)
        }
        StmtKind::Expr(expr) => StmtKind::Expr(substitute(expr, bindings)),
        StmtKind::ForRange(for_range) => {
            let mut for_range = for_range.clone();
            for_range.start = substitute(&for_range.start, bindings);
            for_range.end = substitute(&for_range.end, bindings);
            for_range.body = substitute_block(&for_range.body, bindings);
            StmtKind::ForRange(for_range)
        }
        StmtKind::ForC(for_c) => {
            let mut for_c = for_c.clone();
            for_c.init = Box::new(substitute_stmt(&for_c.init, bindings));
            for_c.condition = substitute(&for_c.condition, bindings);
            for_c.step = Box::new(substitute_stmt(&for_c.step, bindings));
            for_c.body = substitute_block(&for_c.body, bindings);
            StmtKind::ForC(for_c)
        }
        StmtKind::While { condition, body } => StmtKind::While {
            condition: substitute(condition, bindings),
            body: substitute_block(body, bindings),
        },
        StmtKind::Loop(body) => StmtKind::Loop(substitute_block(body, bindings)),
    };
    Stmt {
        kind,
        span: stmt.span,
    }
}
