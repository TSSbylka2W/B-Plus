use crate::ast::{Block, Expr, FunctionItem, Item, ItemKind, LetStmt, Stmt, StmtKind, TypeExpr};
use crate::try_expr::rewrite_expr;
use bpc_diagnostics::ByteSpan;

const SYNTH_SPAN_BASE: u32 = 0x4000_0000;

#[derive(Clone, Copy)]
pub enum TryTarget {
    Result,
    Option,
}

pub struct TryDesugar {
    counter: usize,
    next_span: u32,
}

impl TryTarget {
    fn from_return(ty: &TypeExpr) -> Option<(Self, String)> {
        let TypeExpr::Named(name) = ty else {
            return None;
        };
        if name.starts_with("Result__") {
            return Some((Self::Result, name.clone()));
        }
        if name.starts_with("Option__") {
            return Some((Self::Option, name.clone()));
        }
        None
    }
}

pub fn desugar(items: Vec<Item>) -> Vec<Item> {
    let mut pass = TryDesugar {
        counter: 0,
        next_span: SYNTH_SPAN_BASE,
    };
    items
        .into_iter()
        .map(|mut item| {
            pass.rewrite_item(&mut item);
            item
        })
        .collect()
}

impl TryDesugar {
    pub fn fresh_span(&mut self) -> ByteSpan {
        let start = self.next_span;
        self.next_span = start.saturating_add(2);
        ByteSpan::saturating_new(start, start.saturating_add(1))
    }

    pub fn next_binding(&mut self, prefix: &str) -> String {
        let id = self.counter;
        self.counter += 1;
        format!("__bpc_try_{prefix}_{id}")
    }

    fn rewrite_item(&mut self, item: &mut Item) {
        match &mut item.kind {
            ItemKind::Function(function) => self.rewrite_function(function),
            ItemKind::Impl(impl_item) => {
                for method in &mut impl_item.methods {
                    self.rewrite_function(method);
                }
            }
            _ => {}
        }
    }

    fn rewrite_function(&mut self, function: &mut FunctionItem) {
        let Some((target, enum_name)) = TryTarget::from_return(&function.return_type) else {
            return;
        };
        let span = function.body.span;
        let body = std::mem::replace(
            &mut function.body,
            Block {
                statements: Vec::new(),
                span,
            },
        );
        function.body = self.rewrite_block(body, target, &enum_name);
    }

    fn rewrite_block(&mut self, block: Block, target: TryTarget, enum_name: &str) -> Block {
        Block {
            statements: block
                .statements
                .into_iter()
                .map(|statement| self.rewrite_stmt(statement, target, enum_name))
                .collect(),
            span: block.span,
        }
    }

    fn rewrite_stmt(&mut self, statement: Stmt, target: TryTarget, enum_name: &str) -> Stmt {
        let span = statement.span;
        let kind = match statement.kind {
            StmtKind::Let(let_stmt) => StmtKind::Let(LetStmt {
                keyword: let_stmt.keyword,
                keyword_span: let_stmt.keyword_span,
                mutable: let_stmt.mutable,
                name: let_stmt.name,
                ty: let_stmt.ty,
                init: let_stmt
                    .init
                    .map(|init| self.rewrite_expr(init, target, enum_name)),
            }),
            StmtKind::Expr(expr) => StmtKind::Expr(self.rewrite_expr(expr, target, enum_name)),
            StmtKind::ForRange(for_range) => StmtKind::ForRange(crate::ast::ForRangeStmt {
                name: for_range.name,
                start: self.rewrite_expr(for_range.start, target, enum_name),
                end: self.rewrite_expr(for_range.end, target, enum_name),
                inclusive: for_range.inclusive,
                body: self.rewrite_block(for_range.body, target, enum_name),
            }),
            StmtKind::ForC(for_c) => StmtKind::ForC(crate::ast::ForCStmt {
                init: Box::new(self.rewrite_stmt(*for_c.init, target, enum_name)),
                condition: self.rewrite_expr(for_c.condition, target, enum_name),
                step: Box::new(self.rewrite_stmt(*for_c.step, target, enum_name)),
                body: self.rewrite_block(for_c.body, target, enum_name),
            }),
            StmtKind::While { condition, body } => StmtKind::While {
                condition: self.rewrite_expr(condition, target, enum_name),
                body: self.rewrite_block(body, target, enum_name),
            },
            StmtKind::Loop(body) => StmtKind::Loop(self.rewrite_block(body, target, enum_name)),
        };
        Stmt::new(kind, span)
    }

    fn rewrite_expr(&mut self, expr: Expr, target: TryTarget, enum_name: &str) -> Expr {
        rewrite_expr(expr, target, enum_name, self)
    }
}
