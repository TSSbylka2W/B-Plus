use super::ast::{
    Block, EntryItem, Expr, ExprKind, FieldInit, ForCStmt, ForRangeStmt, FunctionItem, Item,
    ItemKind, Literal, MatchArm, Program, SizeofOperand, Stmt, StmtKind, TestItem,
};
use super::comptime_eval::{Evaluator, FnDef, Fns};

pub fn fold_program(program: &Program) -> Program {
    let fns = collect_fns(program.items());
    if fns.is_empty() {
        return program.clone();
    }
    let items = program
        .items()
        .iter()
        .map(|item| fold_item(item.clone(), &fns))
        .collect();
    let tests = program
        .tests()
        .iter()
        .map(|test| TestItem {
            name: test.name.clone(),
            body: fold_block(test.body.clone(), &fns),
            provided: test.provided.clone(),
            properties: test.properties.clone(),
        })
        .collect();
    Program::new(items)
        .with_tests(tests)
        .with_forbid_unsafe(program.forbid_unsafe())
        .with_allow_legacy_style(program.allow_legacy_style())
}

pub fn fold_items(items: Vec<Item>) -> Vec<Item> {
    let fns = collect_fns(&items);
    if fns.is_empty() {
        return items;
    }
    items
        .into_iter()
        .map(|item| fold_item(item, &fns))
        .collect()
}

fn collect_fns(items: &[Item]) -> Fns {
    let mut fns = Fns::new();
    for item in items {
        if let ItemKind::Function(function) = &item.kind
            && has_attribute(function, "comptime")
        {
            fns.insert(
                function.name.clone(),
                FnDef {
                    params: function
                        .params
                        .iter()
                        .map(|param| param.name.clone())
                        .collect(),
                    body: function.body.clone(),
                },
            );
        }
    }
    fns
}

fn has_attribute(function: &FunctionItem, name: &str) -> bool {
    function
        .attributes
        .iter()
        .any(|attribute| attribute.name == name)
}

fn fold_item(item: Item, fns: &Fns) -> Item {
    let kind = match item.kind {
        ItemKind::Function(mut function) => {
            if !has_attribute(&function, "comptime") {
                function.body = fold_block(function.body, fns);
            }
            ItemKind::Function(function)
        }
        ItemKind::Impl(mut item_impl) => {
            for method in &mut item_impl.methods {
                if !has_attribute(method, "comptime") {
                    method.body = fold_block(method.body.clone(), fns);
                }
            }
            ItemKind::Impl(item_impl)
        }
        ItemKind::Entry(entry) => ItemKind::Entry(EntryItem {
            body: fold_block(entry.body, fns),
            ..entry
        }),
        other => other,
    };
    Item {
        kind,
        span: item.span,
    }
}

fn fold_block(block: Block, fns: &Fns) -> Block {
    Block {
        statements: block
            .statements
            .into_iter()
            .map(|statement| fold_stmt(statement, fns))
            .collect(),
        span: block.span,
    }
}

fn fold_stmt(statement: Stmt, fns: &Fns) -> Stmt {
    let span = statement.span;
    let kind = match statement.kind {
        StmtKind::Let(mut let_stmt) => {
            let_stmt.init = let_stmt.init.map(|init| fold_expr(init, fns));
            StmtKind::Let(let_stmt)
        }
        StmtKind::Expr(expr) => StmtKind::Expr(fold_expr(expr, fns)),
        StmtKind::ForRange(range) => StmtKind::ForRange(ForRangeStmt {
            start: fold_expr(range.start, fns),
            end: fold_expr(range.end, fns),
            body: fold_block(range.body, fns),
            ..range
        }),
        StmtKind::ForC(for_c) => StmtKind::ForC(ForCStmt {
            init: Box::new(fold_stmt(*for_c.init, fns)),
            condition: fold_expr(for_c.condition, fns),
            step: Box::new(fold_stmt(*for_c.step, fns)),
            body: fold_block(for_c.body, fns),
        }),
        StmtKind::While { condition, body } => StmtKind::While {
            condition: fold_expr(condition, fns),
            body: fold_block(body, fns),
        },
        StmtKind::Loop(body) => StmtKind::Loop(fold_block(body, fns)),
    };
    Stmt::new(kind, span)
}

fn fold_expr(expr: Expr, fns: &Fns) -> Expr {
    let span = expr.span;
    let named_arguments = expr.named_arguments;
    let kind = match expr.kind {
        ExprKind::Binary { op, left, right } => ExprKind::Binary {
            op,
            left: Box::new(fold_expr(*left, fns)),
            right: Box::new(fold_expr(*right, fns)),
        },
        ExprKind::Unary { op, operand } => ExprKind::Unary {
            op,
            operand: Box::new(fold_expr(*operand, fns)),
        },
        ExprKind::Call { callee, args } => {
            return fold_call(*callee, args, span, fns, named_arguments.as_ref());
        }
        ExprKind::Member { object, name } => ExprKind::Member {
            object: Box::new(fold_expr(*object, fns)),
            name,
        },
        ExprKind::Index { object, index } => ExprKind::Index {
            object: Box::new(fold_expr(*object, fns)),
            index: Box::new(fold_expr(*index, fns)),
        },
        ExprKind::Array(elements) => {
            ExprKind::Array(elements.into_iter().map(|e| fold_expr(e, fns)).collect())
        }
        ExprKind::ArrayRepeat { element, count } => ExprKind::ArrayRepeat {
            element: Box::new(fold_expr(*element, fns)),
            count,
        },
        ExprKind::StructLiteral { name, fields } => ExprKind::StructLiteral {
            name,
            fields: fields
                .into_iter()
                .map(|field| FieldInit {
                    name: field.name,
                    value: fold_expr(field.value, fns),
                })
                .collect(),
        },
        ExprKind::If {
            condition,
            then_branch,
            else_branch,
        } => ExprKind::If {
            condition: Box::new(fold_expr(*condition, fns)),
            then_branch: fold_block(then_branch, fns),
            else_branch: else_branch.map(|branch| Box::new(fold_expr(*branch, fns))),
        },
        ExprKind::Match { scrutinee, arms } => ExprKind::Match {
            scrutinee: Box::new(fold_expr(*scrutinee, fns)),
            arms: arms
                .into_iter()
                .map(|arm| MatchArm {
                    pattern: arm.pattern,
                    guard: arm.guard.map(|guard| fold_expr(guard, fns)),
                    body: fold_expr(arm.body, fns),
                    span: arm.span,
                })
                .collect(),
        },
        ExprKind::Block(block) => ExprKind::Block(fold_block(block, fns)),
        ExprKind::Range {
            start,
            end,
            inclusive,
        } => ExprKind::Range {
            start: start.map(|value| Box::new(fold_expr(*value, fns))),
            end: end.map(|value| Box::new(fold_expr(*value, fns))),
            inclusive,
        },
        ExprKind::Assign { target, op, value } => ExprKind::Assign {
            target: Box::new(fold_expr(*target, fns)),
            op,
            value: Box::new(fold_expr(*value, fns)),
        },
        ExprKind::Return(value) => {
            ExprKind::Return(value.map(|inner| Box::new(fold_expr(*inner, fns))))
        }
        ExprKind::Try(inner) => ExprKind::Try(Box::new(fold_expr(*inner, fns))),
        ExprKind::Sizeof(operand) => ExprKind::Sizeof(fold_sizeof(operand, fns)),
        ExprKind::Alignof(operand) => ExprKind::Alignof(fold_sizeof(operand, fns)),
        ExprKind::Cast { operand, target } => ExprKind::Cast {
            operand: Box::new(fold_expr(*operand, fns)),
            target,
        },
        ExprKind::Paren(inner) => ExprKind::Paren(Box::new(fold_expr(*inner, fns))),
        other => other,
    };
    Expr::new(kind, span).with_named_arguments(named_arguments)
}

fn fold_sizeof(operand: SizeofOperand, fns: &Fns) -> SizeofOperand {
    match operand {
        SizeofOperand::Expr(inner) => SizeofOperand::Expr(Box::new(fold_expr(*inner, fns))),
        other @ SizeofOperand::Type(_) => other,
    }
}

fn fold_call(
    callee: Expr,
    args: Vec<Expr>,
    span: bpc_diagnostics::ByteSpan,
    fns: &Fns,
    named_arguments: Option<&crate::ast::NamedArguments>,
) -> Expr {
    let callee = fold_expr(callee, fns);
    let args: Vec<Expr> = args.into_iter().map(|arg| fold_expr(arg, fns)).collect();
    let fallback = || {
        Expr::new(
            ExprKind::Call {
                callee: Box::new(callee.clone()),
                args: args.clone(),
            },
            span,
        )
        .with_named_arguments(named_arguments.cloned())
    };
    if named_arguments.is_some() {
        return fallback();
    }
    let ExprKind::Identifier(name) = &callee.kind else {
        return fallback();
    };
    if !fns.contains_key(name) {
        return fallback();
    }
    let mut evaluator = Evaluator::new(fns);
    let values: Option<Vec<i128>> = args.iter().map(|arg| evaluator.const_value(arg)).collect();
    if let Some(values) = values
        && let Some(result) = evaluator.call(name, &values)
    {
        return int_literal(result, span);
    }
    fallback()
}

fn int_literal(value: i128, span: bpc_diagnostics::ByteSpan) -> Expr {
    if value >= 0 {
        return Expr::new(ExprKind::Literal(Literal::Int(value.to_string())), span);
    }
    Expr::new(
        ExprKind::Unary {
            op: super::ast::UnaryOp::Negate,
            operand: Box::new(Expr::new(
                ExprKind::Literal(Literal::Int(value.unsigned_abs().to_string())),
                span,
            )),
        },
        span,
    )
}
