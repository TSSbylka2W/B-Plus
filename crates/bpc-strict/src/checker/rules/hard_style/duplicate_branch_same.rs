use bpc_parser::ast::{Block, Expr, ExprKind, FieldInit, MatchArm, SizeofOperand, Stmt, StmtKind};

fn same_fields(left: &[FieldInit], right: &[FieldInit]) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .zip(right)
            .all(|(a, b)| a.name == b.name && same_expr(&a.value, &b.value))
}

fn same_arms(left: &[MatchArm], right: &[MatchArm]) -> bool {
    left.len() == right.len()
        && left.iter().zip(right).all(|(a, b)| {
            a.pattern == b.pattern
                && same_optional_expr(a.guard.as_ref(), b.guard.as_ref())
                && same_expr(&a.body, &b.body)
        })
}

fn same_operand(left: &SizeofOperand, right: &SizeofOperand) -> bool {
    match (left, right) {
        (SizeofOperand::Type(a), SizeofOperand::Type(b)) => a == b,
        (SizeofOperand::Expr(a), SizeofOperand::Expr(b)) => same_expr(a, b),
        _ => false,
    }
}

fn same_optional_expr(left: Option<&Expr>, right: Option<&Expr>) -> bool {
    match (left, right) {
        (Some(a), Some(b)) => same_expr(a, b),
        (None, None) => true,
        _ => false,
    }
}

fn same_expr(left: &Expr, right: &Expr) -> bool {
    if left.named_arguments != right.named_arguments {
        return false;
    }
    match (&left.kind, &right.kind) {
        (ExprKind::Literal(a), ExprKind::Literal(b)) => a == b,
        (ExprKind::Identifier(a), ExprKind::Identifier(b)) => a == b,
        (
            ExprKind::Binary {
                op: a_op,
                left: a_left,
                right: a_right,
            },
            ExprKind::Binary {
                op: b_op,
                left: b_left,
                right: b_right,
            },
        ) => a_op == b_op && same_expr(a_left, b_left) && same_expr(a_right, b_right),
        (
            ExprKind::Unary {
                op: a_op,
                operand: a_operand,
            },
            ExprKind::Unary {
                op: b_op,
                operand: b_operand,
            },
        ) => a_op == b_op && same_expr(a_operand, b_operand),
        (
            ExprKind::Call {
                callee: a_callee,
                args: a_args,
            },
            ExprKind::Call {
                callee: b_callee,
                args: b_args,
            },
        ) => {
            same_expr(a_callee, b_callee)
                && a_args.len() == b_args.len()
                && a_args.iter().zip(b_args).all(|(a, b)| same_expr(a, b))
        }
        (
            ExprKind::Member {
                object: a_object,
                name: a_name,
            },
            ExprKind::Member {
                object: b_object,
                name: b_name,
            },
        ) => a_name == b_name && same_expr(a_object, b_object),
        (
            ExprKind::Index {
                object: a_object,
                index: a_index,
            },
            ExprKind::Index {
                object: b_object,
                index: b_index,
            },
        ) => same_expr(a_object, b_object) && same_expr(a_index, b_index),
        (ExprKind::Array(a), ExprKind::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(x, y)| same_expr(x, y))
        }
        (
            ExprKind::ArrayRepeat {
                element: a_element,
                count: a_count,
            },
            ExprKind::ArrayRepeat {
                element: b_element,
                count: b_count,
            },
        ) => a_count == b_count && same_expr(a_element, b_element),
        (
            ExprKind::StructLiteral {
                name: a_name,
                fields: a_fields,
            },
            ExprKind::StructLiteral {
                name: b_name,
                fields: b_fields,
            },
        ) => a_name == b_name && same_fields(a_fields, b_fields),
        _ => same_nested_expr(left, right),
    }
}

fn same_nested_expr(left: &Expr, right: &Expr) -> bool {
    match (&left.kind, &right.kind) {
        (
            ExprKind::If {
                condition: a_condition,
                then_branch: a_then,
                else_branch: a_else,
            },
            ExprKind::If {
                condition: b_condition,
                then_branch: b_then,
                else_branch: b_else,
            },
        ) => {
            same_expr(a_condition, b_condition)
                && same_block(a_then, b_then)
                && same_optional_expr(a_else.as_deref(), b_else.as_deref())
        }
        (
            ExprKind::Match {
                scrutinee: a_scrutinee,
                arms: a_arms,
            },
            ExprKind::Match {
                scrutinee: b_scrutinee,
                arms: b_arms,
            },
        ) => same_expr(a_scrutinee, b_scrutinee) && same_arms(a_arms, b_arms),
        (ExprKind::Block(a), ExprKind::Block(b)) => same_block(a, b),
        (
            ExprKind::Range {
                start: a_start,
                end: a_end,
                inclusive: a_inclusive,
            },
            ExprKind::Range {
                start: b_start,
                end: b_end,
                inclusive: b_inclusive,
            },
        ) => {
            a_inclusive == b_inclusive
                && same_optional_expr(a_start.as_deref(), b_start.as_deref())
                && same_optional_expr(a_end.as_deref(), b_end.as_deref())
        }
        (
            ExprKind::Assign {
                target: a_target,
                op: a_op,
                value: a_value,
            },
            ExprKind::Assign {
                target: b_target,
                op: b_op,
                value: b_value,
            },
        ) => a_op == b_op && same_expr(a_target, b_target) && same_expr(a_value, b_value),
        (ExprKind::Return(a), ExprKind::Return(b)) => {
            same_optional_expr(a.as_deref(), b.as_deref())
        }
        (ExprKind::Break, ExprKind::Break) | (ExprKind::Continue, ExprKind::Continue) => true,
        (ExprKind::Try(a), ExprKind::Try(b)) | (ExprKind::Paren(a), ExprKind::Paren(b)) => {
            same_expr(a, b)
        }
        (ExprKind::Sizeof(a), ExprKind::Sizeof(b))
        | (ExprKind::Alignof(a), ExprKind::Alignof(b)) => same_operand(a, b),
        (
            ExprKind::Cast {
                operand: a_operand,
                target: a_target,
            },
            ExprKind::Cast {
                operand: b_operand,
                target: b_target,
            },
        ) => a_target == b_target && same_expr(a_operand, b_operand),
        _ => false,
    }
}

pub(super) fn same_block(left: &Block, right: &Block) -> bool {
    left.statements.len() == right.statements.len()
        && left
            .statements
            .iter()
            .zip(&right.statements)
            .all(|(a, b)| same_stmt(a, b))
}

pub(super) fn same_stmt(left: &Stmt, right: &Stmt) -> bool {
    match (&left.kind, &right.kind) {
        (StmtKind::Let(a), StmtKind::Let(b)) => {
            a.keyword == b.keyword
                && a.mutable == b.mutable
                && a.name == b.name
                && a.ty == b.ty
                && same_optional_expr(a.init.as_ref(), b.init.as_ref())
        }
        (StmtKind::Expr(a), StmtKind::Expr(b)) => same_expr(a, b),
        (StmtKind::ForRange(a), StmtKind::ForRange(b)) => {
            a.name == b.name
                && a.inclusive == b.inclusive
                && same_expr(&a.start, &b.start)
                && same_expr(&a.end, &b.end)
                && same_block(&a.body, &b.body)
        }
        (StmtKind::ForC(a), StmtKind::ForC(b)) => {
            same_stmt(&a.init, &b.init)
                && same_expr(&a.condition, &b.condition)
                && same_stmt(&a.step, &b.step)
                && same_block(&a.body, &b.body)
        }
        (
            StmtKind::While {
                condition: a_condition,
                body: a_body,
            },
            StmtKind::While {
                condition: b_condition,
                body: b_body,
            },
        ) => same_expr(a_condition, b_condition) && same_block(a_body, b_body),
        (StmtKind::Loop(a), StmtKind::Loop(b)) => same_block(a, b),
        _ => false,
    }
}
