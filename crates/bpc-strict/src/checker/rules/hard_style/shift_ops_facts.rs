use super::Context;
use bpc_parser::ast::{
    Block, BinaryOp, Expr, ExprKind, FunctionItem, Literal, StmtKind, TypeExpr,
};
use bpc_typecheck::{IntKind, Ty};
use std::collections::BTreeSet;

const I64_BITS: i128 = 64;

#[derive(Default)]
pub(super) struct Facts {
    pub(super) nonneg: BTreeSet<String>,
    pub(super) bounded: BTreeSet<String>,
    pub(super) guarded_nonneg: BTreeSet<String>,
}

pub(super) fn strip(expr: &Expr) -> &Expr {
    match &expr.kind {
        ExprKind::Paren(inner) => strip(inner),
        _ => expr,
    }
}

pub(super) fn int_literal(expr: &Expr) -> Option<i128> {
    match &strip(expr).kind {
        ExprKind::Literal(Literal::Int(text)) => {
            let cleaned = text.replace('_', "");
            cleaned
                .strip_prefix("0x")
                .or_else(|| cleaned.strip_prefix("0X"))
                .map_or_else(
                    || cleaned.parse::<i128>().ok(),
                    |hex| i128::from_str_radix(hex, 16).ok(),
                )
        }
        ExprKind::Unary {
            op: bpc_parser::ast::UnaryOp::Negate,
            operand,
        } => int_literal(operand).and_then(i128::checked_neg),
        _ => None,
    }
}

pub(super) fn identifier(expr: &Expr) -> Option<&str> {
    match &strip(expr).kind {
        ExprKind::Identifier(name) => Some(name.as_str()),
        _ => None,
    }
}

pub(super) fn is_i64(ctx: &Context<'_>, expr: &Expr) -> bool {
    match ctx.checked.ty_of_expr(expr) {
        Some(Ty::Int(IntKind::I64)) | None => true,
        Some(_) => false,
    }
}

fn unsigned_name(name: &str) -> bool {
    matches!(
        name,
        "u8" | "u16" | "u32" | "u64" | "usize" | "BeU16" | "BeU32" | "BeU64"
    )
}

fn collect_declared(ty: &TypeExpr, name: &str, facts: &mut Facts) {
    match ty {
        TypeExpr::Range { lo, hi, .. } => {
            if lo.as_const().is_some_and(|value| value >= 0) {
                facts.nonneg.insert(name.to_owned());
            }
            if let Some(limit) = hi.as_const() {
                facts.bounded.insert(format!("{name}:{limit}"));
            }
        }
        TypeExpr::Named(type_name) if unsigned_name(type_name) => {
            facts.nonneg.insert(name.to_owned());
        }
        _ => {}
    }
}

fn collect_guards(expr: &Expr, facts: &mut Facts) {
    match &strip(expr).kind {
        ExprKind::Binary {
            op: BinaryOp::LogicalAnd | BinaryOp::LogicalOr,
            left,
            right,
        } => {
            collect_guards(left, facts);
            collect_guards(right, facts);
        }
        ExprKind::Binary { op, left, right } => {
            collect_comparison(*op, left, right, facts);
            collect_comparison(flip(*op), right, left, facts);
        }
        ExprKind::Unary { operand, .. } => collect_guards(operand, facts),
        _ => {}
    }
}

const fn flip(op: BinaryOp) -> BinaryOp {
    match op {
        BinaryOp::Less => BinaryOp::Greater,
        BinaryOp::LessEqual => BinaryOp::GreaterEqual,
        BinaryOp::Greater => BinaryOp::Less,
        BinaryOp::GreaterEqual => BinaryOp::LessEqual,
        other => other,
    }
}

fn collect_comparison(op: BinaryOp, left: &Expr, right: &Expr, facts: &mut Facts) {
    let Some(name) = identifier(left) else {
        return;
    };
    let Some(value) = int_literal(right) else {
        return;
    };
    match op {
        BinaryOp::GreaterEqual if value == 0 => {
            facts.guarded_nonneg.insert(name.to_owned());
        }
        BinaryOp::Greater if value == -1 => {
            facts.guarded_nonneg.insert(name.to_owned());
        }
        BinaryOp::LessEqual | BinaryOp::Less => {
            let limit = if op == BinaryOp::Less {
                value.saturating_sub(1)
            } else {
                value
            };
            facts.bounded.insert(format!("{name}:{limit}"));
        }
        _ => {}
    }
}

fn collect_block_facts(block: &Block, facts: &mut Facts) {
    for statement in &block.statements {
        match &statement.kind {
            StmtKind::Let(binding) => {
                if let Some(ty) = &binding.ty {
                    collect_declared(ty, &binding.name, facts);
                }
                if let Some(init) = &binding.init {
                    collect_expr_facts(init, facts);
                }
            }
            StmtKind::Expr(expr) => collect_expr_facts(expr, facts),
            StmtKind::ForRange(for_range) => {
                collect_block_facts(&for_range.body, facts);
            }
            StmtKind::ForC(for_c) => {
                collect_block_facts(&for_c.body, facts);
            }
            StmtKind::While { condition, body } => {
                collect_guards(condition, facts);
                collect_block_facts(body, facts);
            }
            StmtKind::Loop(body) => collect_block_facts(body, facts),
        }
    }
}

fn collect_expr_facts(expr: &Expr, facts: &mut Facts) {
    match &expr.kind {
        ExprKind::If {
            condition,
            then_branch,
            else_branch,
        } => {
            collect_guards(condition, facts);
            collect_block_facts(then_branch, facts);
            if let Some(branch) = else_branch {
                collect_expr_facts(branch, facts);
            }
        }
        ExprKind::Binary { left, right, .. } => {
            collect_expr_facts(left, facts);
            collect_expr_facts(right, facts);
        }
        ExprKind::Unary { operand, .. }
        | ExprKind::Paren(operand)
        | ExprKind::Try(operand)
        | ExprKind::Cast { operand, .. } => collect_expr_facts(operand, facts),
        ExprKind::Member { object, .. } => collect_expr_facts(object, facts),
        ExprKind::Call { callee, args } => {
            collect_expr_facts(callee, facts);
            for argument in args {
                collect_expr_facts(argument, facts);
            }
        }
        ExprKind::Index { object, index } => {
            collect_expr_facts(object, facts);
            collect_expr_facts(index, facts);
        }
        ExprKind::Array(elements) => {
            for element in elements {
                collect_expr_facts(element, facts);
            }
        }
        ExprKind::ArrayRepeat { element, .. } => collect_expr_facts(element, facts),
        ExprKind::StructLiteral { fields, .. } => {
            for field in fields {
                collect_expr_facts(&field.value, facts);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            collect_expr_facts(scrutinee, facts);
            for arm in arms {
                collect_expr_facts(&arm.body, facts);
            }
        }
        ExprKind::Block(block) => collect_block_facts(block, facts),
        ExprKind::Range { start, end, .. } => {
            if let Some(start) = start {
                collect_expr_facts(start, facts);
            }
            if let Some(end) = end {
                collect_expr_facts(end, facts);
            }
        }
        ExprKind::Assign { target, value, .. } => {
            collect_expr_facts(target, facts);
            collect_expr_facts(value, facts);
        }
        ExprKind::Return(Some(value)) => collect_expr_facts(value, facts),
        _ => {}
    }
}

pub(super) fn facts_for(function: &FunctionItem) -> Facts {
    let mut facts = Facts::default();
    for param in &function.params {
        collect_declared(&param.ty, &param.name, &mut facts);
    }
    collect_block_facts(&function.body, &mut facts);
    facts
}

pub(super) fn nonneg_expr(expr: &Expr, facts: &Facts) -> bool {
    let expr = strip(expr);
    match &expr.kind {
        ExprKind::Literal(Literal::Int(_)) => int_literal(expr).is_some_and(|value| value >= 0),
        ExprKind::Literal(Literal::Bool(_)) => true,
        ExprKind::Identifier(name) => facts.nonneg.contains(name),
        ExprKind::Binary {
            op: BinaryOp::BitAnd,
            left,
            right,
        } => nonneg_expr(left, facts) || nonneg_expr(right, facts),
        ExprKind::Binary {
            op: BinaryOp::ShiftRight,
            left,
            ..
        } => nonneg_expr(left, facts),
        ExprKind::Cast { operand, .. } => nonneg_expr(operand, facts),
        ExprKind::Paren(inner) => nonneg_expr(inner, facts),
        _ => false,
    }
}

pub(super) fn limit_for(name: &str, facts: &Facts, shift: Option<i128>) -> bool {
    let required = shift.map_or(1_i128, |amount| {
        if !(1..I64_BITS).contains(&amount) {
            return -1;
        }
        (1_i128 << (I64_BITS - amount)) - 1
    });
    if required < 0 || (!facts.guarded_nonneg.contains(name) && !facts.nonneg.contains(name)) {
        return false;
    }
    facts.bounded.iter().any(|entry| {
        entry
            .strip_prefix(name)
            .and_then(|rest| rest.strip_prefix(':'))
            .and_then(|value| value.parse::<i128>().ok())
            .is_some_and(|limit| limit >= 0 && limit <= required)
    })
}
