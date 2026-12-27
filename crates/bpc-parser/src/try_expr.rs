use crate::ast::{Block, Expr, ExprKind, FieldInit, MatchArm, SizeofOperand, Stmt, StmtKind};
use crate::try_desugar::{TryDesugar, TryTarget};
use crate::try_lower::lower_try;

fn rewrite_block(block: Block, target: TryTarget, enum_name: &str, pass: &mut TryDesugar) -> Block {
    Block {
        statements: block
            .statements
            .into_iter()
            .map(|statement| rewrite_stmt(statement, target, enum_name, pass))
            .collect(),
        span: block.span,
    }
}
fn rewrite_stmt(
    statement: Stmt,
    target: TryTarget,
    enum_name: &str,
    pass: &mut TryDesugar,
) -> Stmt {
    let span = statement.span;
    let kind = match statement.kind {
        StmtKind::Let(let_stmt) => StmtKind::Let(crate::ast::LetStmt {
            keyword: let_stmt.keyword,
            keyword_span: let_stmt.keyword_span,
            mutable: let_stmt.mutable,
            name: let_stmt.name,
            ty: let_stmt.ty,
            init: let_stmt
                .init
                .map(|init| rewrite_expr(init, target, enum_name, pass)),
        }),
        StmtKind::Expr(expr) => StmtKind::Expr(rewrite_expr(expr, target, enum_name, pass)),
        StmtKind::ForRange(for_range) => StmtKind::ForRange(crate::ast::ForRangeStmt {
            name: for_range.name,
            start: rewrite_expr(for_range.start, target, enum_name, pass),
            end: rewrite_expr(for_range.end, target, enum_name, pass),
            inclusive: for_range.inclusive,
            body: rewrite_block(for_range.body, target, enum_name, pass),
        }),
        StmtKind::ForC(for_c) => StmtKind::ForC(crate::ast::ForCStmt {
            init: Box::new(rewrite_stmt(*for_c.init, target, enum_name, pass)),
            condition: rewrite_expr(for_c.condition, target, enum_name, pass),
            step: Box::new(rewrite_stmt(*for_c.step, target, enum_name, pass)),
            body: rewrite_block(for_c.body, target, enum_name, pass),
        }),
        StmtKind::While { condition, body } => StmtKind::While {
            condition: rewrite_expr(condition, target, enum_name, pass),
            body: rewrite_block(body, target, enum_name, pass),
        },
        StmtKind::Loop(body) => StmtKind::Loop(rewrite_block(body, target, enum_name, pass)),
    };
    Stmt::new(kind, span)
}

pub fn rewrite_expr(expr: Expr, target: TryTarget, enum_name: &str, pass: &mut TryDesugar) -> Expr {
    let span = expr.span;
    let named_arguments = expr.named_arguments;
    match expr.kind {
        ExprKind::Try(inner) => {
            let inner = rewrite_expr(*inner, target, enum_name, pass);
            lower_try(inner, span, target, enum_name, pass)
        }
        kind => {
            let kind = rewrite_kind(kind, target, enum_name, pass);
            Expr::new(kind, span).with_named_arguments(named_arguments)
        }
    }
}

fn rewrite_kind(
    kind: ExprKind,
    target: TryTarget,
    enum_name: &str,
    pass: &mut TryDesugar,
) -> ExprKind {
    match kind {
        ExprKind::Try(inner) => {
            ExprKind::Try(Box::new(rewrite_expr(*inner, target, enum_name, pass)))
        }
        kind @ (ExprKind::Literal(_)
        | ExprKind::Identifier(_)
        | ExprKind::Break
        | ExprKind::Continue) => kind,
        ExprKind::Binary { op, left, right } => ExprKind::Binary {
            op,
            left: Box::new(rewrite_expr(*left, target, enum_name, pass)),
            right: Box::new(rewrite_expr(*right, target, enum_name, pass)),
        },
        ExprKind::Unary { op, operand } => ExprKind::Unary {
            op,
            operand: Box::new(rewrite_expr(*operand, target, enum_name, pass)),
        },
        ExprKind::Call { callee, args } => ExprKind::Call {
            callee: Box::new(rewrite_expr(*callee, target, enum_name, pass)),
            args: args
                .into_iter()
                .map(|arg| rewrite_expr(arg, target, enum_name, pass))
                .collect(),
        },
        ExprKind::Member { object, name } => ExprKind::Member {
            object: Box::new(rewrite_expr(*object, target, enum_name, pass)),
            name,
        },
        ExprKind::Index { object, index } => ExprKind::Index {
            object: Box::new(rewrite_expr(*object, target, enum_name, pass)),
            index: Box::new(rewrite_expr(*index, target, enum_name, pass)),
        },
        kind @ (ExprKind::Array(_) | ExprKind::ArrayRepeat { .. }) => {
            rewrite_array_kind(kind, target, enum_name, pass)
        }
        ExprKind::StructLiteral { name, fields } => ExprKind::StructLiteral {
            name,
            fields: fields
                .into_iter()
                .map(|field| FieldInit {
                    name: field.name,
                    value: rewrite_expr(field.value, target, enum_name, pass),
                })
                .collect(),
        },
        ExprKind::If {
            condition,
            then_branch,
            else_branch,
        } => rewrite_if(
            *condition,
            then_branch,
            else_branch,
            target,
            enum_name,
            pass,
        ),
        ExprKind::Match { scrutinee, arms } => {
            rewrite_match(*scrutinee, arms, target, enum_name, pass)
        }
        ExprKind::Block(block) => ExprKind::Block(rewrite_block(block, target, enum_name, pass)),
        ExprKind::Range {
            start,
            end,
            inclusive,
        } => ExprKind::Range {
            start: start.map(|inner| Box::new(rewrite_expr(*inner, target, enum_name, pass))),
            end: end.map(|inner| Box::new(rewrite_expr(*inner, target, enum_name, pass))),
            inclusive,
        },
        ExprKind::Assign {
            target: place,
            op,
            value,
        } => ExprKind::Assign {
            target: Box::new(rewrite_expr(*place, target, enum_name, pass)),
            op,
            value: Box::new(rewrite_expr(*value, target, enum_name, pass)),
        },
        ExprKind::Return(value) => ExprKind::Return(
            value.map(|value| Box::new(rewrite_expr(*value, target, enum_name, pass))),
        ),
        kind @ (ExprKind::Sizeof(_) | ExprKind::Alignof(_)) => {
            rewrite_sizeof_kind(kind, target, enum_name, pass)
        }

        ExprKind::Cast {
            operand,
            target: cast_ty,
        } => ExprKind::Cast {
            operand: Box::new(rewrite_expr(*operand, target, enum_name, pass)),
            target: cast_ty,
        },
        ExprKind::Paren(inner) => {
            ExprKind::Paren(Box::new(rewrite_expr(*inner, target, enum_name, pass)))
        }
    }
}

fn rewrite_array_kind(
    kind: ExprKind,
    target: TryTarget,
    enum_name: &str,
    pass: &mut TryDesugar,
) -> ExprKind {
    match kind {
        ExprKind::Array(elements) => ExprKind::Array(
            elements
                .into_iter()
                .map(|element| rewrite_expr(element, target, enum_name, pass))
                .collect(),
        ),
        ExprKind::ArrayRepeat { element, count } => ExprKind::ArrayRepeat {
            element: Box::new(rewrite_expr(*element, target, enum_name, pass)),
            count,
        },
        other => other,
    }
}

fn rewrite_sizeof_kind(
    kind: ExprKind,
    target: TryTarget,
    enum_name: &str,
    pass: &mut TryDesugar,
) -> ExprKind {
    match kind {
        ExprKind::Sizeof(operand) => {
            ExprKind::Sizeof(rewrite_sizeof(operand, target, enum_name, pass))
        }
        ExprKind::Alignof(operand) => {
            ExprKind::Alignof(rewrite_sizeof(operand, target, enum_name, pass))
        }
        other => other,
    }
}

fn rewrite_if(
    condition: Expr,
    then_branch: Block,
    else_branch: Option<Box<Expr>>,
    target: TryTarget,
    enum_name: &str,
    pass: &mut TryDesugar,
) -> ExprKind {
    ExprKind::If {
        condition: Box::new(rewrite_expr(condition, target, enum_name, pass)),
        then_branch: rewrite_block(then_branch, target, enum_name, pass),
        else_branch: else_branch
            .map(|branch| Box::new(rewrite_expr(*branch, target, enum_name, pass))),
    }
}

fn rewrite_match(
    scrutinee: Expr,
    arms: Vec<MatchArm>,
    target: TryTarget,
    enum_name: &str,
    pass: &mut TryDesugar,
) -> ExprKind {
    ExprKind::Match {
        scrutinee: Box::new(rewrite_expr(scrutinee, target, enum_name, pass)),
        arms: arms
            .into_iter()
            .map(|arm| MatchArm {
                pattern: arm.pattern,
                guard: arm
                    .guard
                    .map(|guard| rewrite_expr(guard, target, enum_name, pass)),
                body: rewrite_expr(arm.body, target, enum_name, pass),
                span: arm.span,
            })
            .collect(),
    }
}

fn rewrite_sizeof(
    operand: SizeofOperand,
    target: TryTarget,
    enum_name: &str,
    pass: &mut TryDesugar,
) -> SizeofOperand {
    match operand {
        SizeofOperand::Type(ty) => SizeofOperand::Type(ty),
        SizeofOperand::Expr(expr) => {
            SizeofOperand::Expr(Box::new(rewrite_expr(*expr, target, enum_name, pass)))
        }
    }
}
