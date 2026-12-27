use crate::ast::{
    Block, Expr, ExprKind, FieldInit, ForCStmt, ForRangeStmt, Item, ItemKind, LetKeyword, LetStmt,
    MatchArm, Stmt, StmtKind, TestItem,
};
use bpc_diagnostics::ByteSpan;

pub fn desugar(items: Vec<Item>) -> Vec<Item> {
    items
        .into_iter()
        .map(|mut item| {
            if let ItemKind::Function(function) = &mut item.kind {
                let span = function.body.span;
                let body = std::mem::replace(
                    &mut function.body,
                    Block {
                        statements: Vec::new(),
                        span,
                    },
                );
                function.body = desugar_body(body);
            }
            item
        })
        .collect()
}

pub fn desugar_tests(tests: Vec<TestItem>) -> Vec<TestItem> {
    tests
        .into_iter()
        .map(|test| TestItem {
            name: test.name,
            body: desugar_body(test.body),
            provided: test.provided,
            properties: test.properties,
        })
        .collect()
}

fn defer_block(stmt: &Stmt) -> Option<Block> {
    let StmtKind::Expr(expr) = &stmt.kind else {
        return None;
    };
    let ExprKind::Call { callee, args } = &expr.kind else {
        return None;
    };
    if !matches!(&callee.kind, ExprKind::Identifier(name) if name == "defer") {
        return None;
    }
    if args.len() != 1 {
        return None;
    }
    match &args[0].kind {
        ExprKind::Block(block) => Some(block.clone()),
        _ => None,
    }
}

fn desugar_body(body: Block) -> Block {
    let mut defers = Vec::new();
    let mut kept = Vec::new();
    for statement in body.statements {
        match defer_block(&statement) {
            Some(block) => defers.push(block),
            None => kept.push(statement),
        }
    }
    if defers.is_empty() {
        return Block {
            statements: kept,
            span: body.span,
        };
    }
    defers.reverse();
    let ends_with_return = kept
        .last()
        .is_some_and(|statement| matches!(&statement.kind, StmtKind::Expr(expr) if matches!(expr.kind, ExprKind::Return(_))));
    let mut context = Defer { defers, counter: 0 };
    let mut statements = context.rewrite_statements(kept);
    if !ends_with_return {
        for block in &context.defers {
            statements.extend(block.statements.iter().cloned());
        }
    }
    Block {
        statements,
        span: body.span,
    }
}

struct Defer {
    defers: Vec<Block>,
    counter: usize,
}

impl Defer {
    fn defers_statements(&self) -> Vec<Stmt> {
        let mut statements = Vec::new();
        for block in &self.defers {
            statements.extend(block.statements.iter().cloned());
        }
        statements
    }

    fn rewrite_statements(&mut self, statements: Vec<Stmt>) -> Vec<Stmt> {
        statements
            .into_iter()
            .map(|statement| self.rewrite_stmt(statement))
            .collect()
    }

    fn rewrite_block(&mut self, block: Block) -> Block {
        Block {
            statements: self.rewrite_statements(block.statements),
            span: block.span,
        }
    }

    fn rewrite_stmt(&mut self, statement: Stmt) -> Stmt {
        let span = statement.span;
        let kind = match statement.kind {
            StmtKind::Let(let_stmt) => StmtKind::Let(LetStmt {
                keyword: let_stmt.keyword,
                keyword_span: let_stmt.keyword_span,
                mutable: let_stmt.mutable,
                name: let_stmt.name,
                ty: let_stmt.ty,
                init: let_stmt.init.map(|init| self.rewrite_expr(init)),
            }),
            StmtKind::Expr(expr) => StmtKind::Expr(self.rewrite_expr(expr)),
            StmtKind::ForRange(for_range) => StmtKind::ForRange(ForRangeStmt {
                name: for_range.name,
                start: self.rewrite_expr(for_range.start),
                end: self.rewrite_expr(for_range.end),
                inclusive: for_range.inclusive,
                body: self.rewrite_block(for_range.body),
            }),
            StmtKind::ForC(for_c) => StmtKind::ForC(ForCStmt {
                init: Box::new(self.rewrite_stmt(*for_c.init)),
                condition: self.rewrite_expr(for_c.condition),
                step: Box::new(self.rewrite_stmt(*for_c.step)),
                body: self.rewrite_block(for_c.body),
            }),
            StmtKind::While { condition, body } => StmtKind::While {
                condition: self.rewrite_expr(condition),
                body: self.rewrite_block(body),
            },
            StmtKind::Loop(body) => StmtKind::Loop(self.rewrite_block(body)),
        };
        Stmt::new(kind, span)
    }

    fn rewrite_expr(&mut self, expr: Expr) -> Expr {
        let Expr {
            kind,
            span,
            named_arguments,
        } = expr;
        let kind = match kind {
            ExprKind::Return(value) => return self.rewrite_return(value, span),
            ExprKind::Literal(literal) => ExprKind::Literal(literal),
            ExprKind::Identifier(name) => ExprKind::Identifier(name),
            ExprKind::Binary { op, left, right } => ExprKind::Binary {
                op,
                left: Box::new(self.rewrite_expr(*left)),
                right: Box::new(self.rewrite_expr(*right)),
            },
            ExprKind::Unary { op, operand } => ExprKind::Unary {
                op,
                operand: Box::new(self.rewrite_expr(*operand)),
            },
            ExprKind::Call { callee, args } => ExprKind::Call {
                callee: Box::new(self.rewrite_expr(*callee)),
                args: args.into_iter().map(|arg| self.rewrite_expr(arg)).collect(),
            },
            ExprKind::Member { object, name } => ExprKind::Member {
                object: Box::new(self.rewrite_expr(*object)),
                name,
            },
            ExprKind::Index { object, index } => ExprKind::Index {
                object: Box::new(self.rewrite_expr(*object)),
                index: Box::new(self.rewrite_expr(*index)),
            },
            ExprKind::Array(elements) => ExprKind::Array(
                elements
                    .into_iter()
                    .map(|element| self.rewrite_expr(element))
                    .collect(),
            ),
            ExprKind::ArrayRepeat { element, count } => ExprKind::ArrayRepeat {
                element: Box::new(self.rewrite_expr(*element)),
                count,
            },
            ExprKind::StructLiteral { name, fields } => ExprKind::StructLiteral {
                name,
                fields: fields
                    .into_iter()
                    .map(|field| FieldInit {
                        name: field.name,
                        value: self.rewrite_expr(field.value),
                    })
                    .collect(),
            },
            ExprKind::If {
                condition,
                then_branch,
                else_branch,
            } => ExprKind::If {
                condition: Box::new(self.rewrite_expr(*condition)),
                then_branch: self.rewrite_block(then_branch),
                else_branch: else_branch.map(|branch| Box::new(self.rewrite_expr(*branch))),
            },
            ExprKind::Match { scrutinee, arms } => ExprKind::Match {
                scrutinee: Box::new(self.rewrite_expr(*scrutinee)),
                arms: arms
                    .into_iter()
                    .map(|arm| MatchArm {
                        pattern: arm.pattern,
                        guard: arm.guard.map(|guard| self.rewrite_expr(guard)),
                        body: self.rewrite_expr(arm.body),
                        span: arm.span,
                    })
                    .collect(),
            },
            ExprKind::Block(block) => ExprKind::Block(self.rewrite_block(block)),
            ExprKind::Range {
                start,
                end,
                inclusive,
            } => ExprKind::Range {
                start: start.map(|inner| Box::new(self.rewrite_expr(*inner))),
                end: end.map(|inner| Box::new(self.rewrite_expr(*inner))),
                inclusive,
            },
            ExprKind::Assign { target, op, value } => ExprKind::Assign {
                target: Box::new(self.rewrite_expr(*target)),
                op,
                value: Box::new(self.rewrite_expr(*value)),
            },
            ExprKind::Break => ExprKind::Break,
            ExprKind::Continue => ExprKind::Continue,
            ExprKind::Try(inner) => ExprKind::Try(Box::new(self.rewrite_expr(*inner))),
            ExprKind::Sizeof(operand) => ExprKind::Sizeof(operand),
            ExprKind::Alignof(operand) => ExprKind::Alignof(operand),
            ExprKind::Cast { operand, target } => ExprKind::Cast {
                operand: Box::new(self.rewrite_expr(*operand)),
                target,
            },
            ExprKind::Paren(inner) => ExprKind::Paren(Box::new(self.rewrite_expr(*inner))),
        };
        Expr::new(kind, span).with_named_arguments(named_arguments)
    }

    fn rewrite_return(&mut self, value: Option<Box<Expr>>, span: ByteSpan) -> Expr {
        let Some(value) = value else {
            let mut statements = self.defers_statements();
            let ret = Expr::new(ExprKind::Return(None), span);
            statements.push(Stmt::new(StmtKind::Expr(ret), span));
            return Expr::new(ExprKind::Block(Block { statements, span }), span);
        };
        let value = self.rewrite_expr(*value);
        let name = format!("__bplus_defer_result_{}", self.counter);
        self.counter += 1;
        let let_stmt = Stmt::new(
            StmtKind::Let(LetStmt {
                keyword: LetKeyword::Let,
                keyword_span: span,
                mutable: false,
                name: name.clone(),
                ty: None,
                init: Some(value),
            }),
            span,
        );
        let mut statements = vec![let_stmt];
        statements.extend(self.defers_statements());
        let ident = Expr::new(ExprKind::Identifier(name), span);
        let ret = Expr::new(ExprKind::Return(Some(Box::new(ident))), span);
        statements.push(Stmt::new(StmtKind::Expr(ret), span));
        Expr::new(ExprKind::Block(Block { statements, span }), span)
    }
}
