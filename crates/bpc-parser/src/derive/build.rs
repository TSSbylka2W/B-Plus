use crate::ast::{
    AssignOp, BinaryOp, Block, Expr, ExprKind, FieldInit, ForRangeStmt, LetKeyword, LetStmt,
    Literal, Stmt, StmtKind, TypeExpr, UnaryOp,
};
use bpc_diagnostics::ByteSpan;

pub(super) struct Builder {
    next: u32,
}

impl Builder {
    pub(super) const fn new(start: u32) -> Self {
        Self { next: start }
    }

    pub(super) fn span(&mut self) -> ByteSpan {
        let start = self.next;
        self.next = self.next.saturating_add(2);
        ByteSpan::saturating_new(start, start.saturating_add(1))
    }

    pub(super) fn expr(&mut self, kind: ExprKind) -> Expr {
        Expr::new(kind, self.span())
    }

    pub(super) fn stmt(&mut self, kind: StmtKind) -> Stmt {
        Stmt::new(kind, self.span())
    }

    pub(super) fn ident(&mut self, name: &str) -> Expr {
        self.expr(ExprKind::Identifier(name.to_owned()))
    }

    pub(super) fn literal(&mut self, literal: Literal) -> Expr {
        self.expr(ExprKind::Literal(literal))
    }

    pub(super) fn int(&mut self, value: i64) -> Expr {
        self.literal(Literal::Int(value.to_string()))
    }

    pub(super) fn string(&mut self, value: &str) -> Expr {
        let quoted = quote_string(value);
        self.literal(Literal::String(quoted))
    }

    pub(super) fn boolean(&mut self, value: bool) -> Expr {
        self.literal(Literal::Bool(value))
    }

    pub(super) fn member(&mut self, object: Expr, name: &str) -> Expr {
        self.expr(ExprKind::Member {
            object: Box::new(object),
            name: name.to_owned(),
        })
    }

    pub(super) fn call(&mut self, callee: Expr, args: Vec<Expr>) -> Expr {
        self.expr(ExprKind::Call {
            callee: Box::new(callee),
            args,
        })
    }

    pub(super) fn call_name(&mut self, name: &str, args: Vec<Expr>) -> Expr {
        let callee = self.ident(name);
        self.call(callee, args)
    }

    pub(super) fn binary(&mut self, op: BinaryOp, left: Expr, right: Expr) -> Expr {
        self.expr(ExprKind::Binary {
            op,
            left: Box::new(left),
            right: Box::new(right),
        })
    }

    pub(super) fn unary(&mut self, op: UnaryOp, operand: Expr) -> Expr {
        self.expr(ExprKind::Unary {
            op,
            operand: Box::new(operand),
        })
    }

    pub(super) fn cast(&mut self, operand: Expr, target: TypeExpr) -> Expr {
        self.expr(ExprKind::Cast {
            operand: Box::new(operand),
            target,
        })
    }

    pub(super) fn index(&mut self, object: Expr, index: Expr) -> Expr {
        self.expr(ExprKind::Index {
            object: Box::new(object),
            index: Box::new(index),
        })
    }

    pub(super) fn assign_expr(&mut self, target: Expr, value: Expr) -> Expr {
        self.expr(ExprKind::Assign {
            target: Box::new(target),
            op: AssignOp::Assign,
            value: Box::new(value),
        })
    }

    pub(super) fn struct_literal(&mut self, name: &str, fields: Vec<(&str, Expr)>) -> Expr {
        let fields = fields
            .into_iter()
            .map(|(field, value)| FieldInit {
                name: field.to_owned(),
                value,
            })
            .collect();
        self.expr(ExprKind::StructLiteral {
            name: name.to_owned(),
            fields,
        })
    }

    pub(super) fn enum_value(&mut self, enum_name: &str, variant: &str, args: Vec<Expr>) -> Expr {
        let base = self.ident(enum_name);
        let callee = self.member(base, variant);
        if args.is_empty() {
            callee
        } else {
            self.call(callee, args)
        }
    }

    pub(super) fn block(&mut self, statements: Vec<Stmt>) -> Block {
        let span = self.span();
        Block { statements, span }
    }

    pub(super) fn block_expr(&mut self, statements: Vec<Stmt>) -> Expr {
        let block = self.block(statements);
        self.expr(ExprKind::Block(block))
    }

    pub(super) fn expr_stmt(&mut self, expr: Expr) -> Stmt {
        self.stmt(StmtKind::Expr(expr))
    }

    pub(super) fn let_var(&mut self, name: &str, ty: TypeExpr, init: Option<Expr>) -> Stmt {
        let keyword_span = self.span();
        self.stmt(StmtKind::Let(LetStmt {
            keyword: LetKeyword::Var,
            keyword_span,
            mutable: true,
            name: name.to_owned(),
            ty: Some(ty),
            init,
        }))
    }

    pub(super) fn assign_stmt(&mut self, target: Expr, value: Expr) -> Stmt {
        let expr = self.assign_expr(target, value);
        self.expr_stmt(expr)
    }

    pub(super) fn return_stmt(&mut self, value: Expr) -> Stmt {
        let expr = self.expr(ExprKind::Return(Some(Box::new(value))));
        self.expr_stmt(expr)
    }

    pub(super) fn for_range(
        &mut self,
        name: &str,
        start: Expr,
        end: Expr,
        statements: Vec<Stmt>,
    ) -> Stmt {
        let body = self.block(statements);
        self.stmt(StmtKind::ForRange(ForRangeStmt {
            name: name.to_owned(),
            start,
            end,
            inclusive: false,
            body,
        }))
    }

    pub(super) fn if_stmt(&mut self, condition: Expr, body: Vec<Stmt>) -> Stmt {
        let then_branch = self.block(body);
        let expr = self.expr(ExprKind::If {
            condition: Box::new(condition),
            then_branch,
            else_branch: None,
        });
        self.expr_stmt(expr)
    }

    pub(super) fn if_expr(&mut self, condition: Expr, then_value: Expr, else_value: Expr) -> Expr {
        let then_stmt = self.expr_stmt(then_value);
        let then_branch = self.block(vec![then_stmt]);
        let else_stmt = self.expr_stmt(else_value);
        let else_block = self.block_expr(vec![else_stmt]);
        self.expr(ExprKind::If {
            condition: Box::new(condition),
            then_branch,
            else_branch: Some(Box::new(else_block)),
        })
    }

    pub(super) fn not(&mut self, value: Expr) -> Expr {
        self.unary(UnaryOp::Not, value)
    }

    pub(super) fn string_concat(&mut self, left: Expr, right: Expr) -> Expr {
        self.call_name("str_concat", vec![left, right])
    }
}

fn quote_string(value: &str) -> String {
    let mut quoted = String::with_capacity(value.len().saturating_add(2));
    quoted.push('"');
    for ch in value.chars() {
        match ch {
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            '\n' => quoted.push_str("\\n"),
            '\r' => quoted.push_str("\\r"),
            '\t' => quoted.push_str("\\t"),
            '\0' => quoted.push_str("\\0"),
            other => quoted.push(other),
        }
    }
    quoted.push('"');
    quoted
}
