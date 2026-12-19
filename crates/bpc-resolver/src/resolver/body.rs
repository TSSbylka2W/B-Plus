use super::Resolver;
use crate::def::DefKind;
use crate::scope::ScopeKind;
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{AssignOp, Block, ExprKind, LetStmt, Stmt, StmtKind};

impl Resolver<'_> {
    pub(super) fn resolve_block(&mut self, block: &Block) {
        let previous = self.current_scope;
        let scope = self.create_scope(ScopeKind::Block, Some(previous), self.current_owner);
        self.current_scope = scope;
        for statement in &block.statements {
            self.resolve_stmt(statement);
        }
        self.current_scope = previous;
    }

    pub(super) fn resolve_stmt(&mut self, statement: &Stmt) {
        match &statement.kind {
            StmtKind::Let(let_stmt) => {
                self.resolve_let_initializers(let_stmt, statement.span);
                let _ = self.define(
                    DefKind::Local,
                    &let_stmt.name,
                    statement.span,
                    self.current_owner,
                );
            }
            StmtKind::Expr(expr) => self.resolve_expr(expr),
            StmtKind::ForRange(for_range) => {
                self.resolve_expr(&for_range.start);
                self.resolve_expr(&for_range.end);
                let previous = self.current_scope;
                let scope = self.create_scope(ScopeKind::Block, Some(previous), self.current_owner);
                self.current_scope = scope;
                let _ = self.define(
                    DefKind::Local,
                    &for_range.name,
                    statement.span,
                    self.current_owner,
                );
                self.resolve_block(&for_range.body);
                self.current_scope = previous;
            }
            StmtKind::ForC(for_c) => {
                let previous = self.current_scope;
                let scope = self.create_scope(ScopeKind::Block, Some(previous), self.current_owner);
                self.current_scope = scope;
                self.resolve_for_c_init(&for_c.init);
                self.resolve_expr(&for_c.condition);
                self.resolve_stmt(&for_c.step);
                self.resolve_block(&for_c.body);
                self.current_scope = previous;
            }
            StmtKind::While { condition, body } => {
                self.resolve_expr(condition);
                self.resolve_block(body);
            }
            StmtKind::Loop(body) => self.resolve_block(body),
        }
    }

    fn resolve_for_c_init(&mut self, statement: &Stmt) {
        let StmtKind::Expr(expr) = &statement.kind else {
            self.resolve_stmt(statement);
            return;
        };
        let ExprKind::Assign {
            target,
            op: AssignOp::Assign,
            value,
        } = &expr.kind
        else {
            self.resolve_stmt(statement);
            return;
        };
        let ExprKind::Identifier(name) = &target.kind else {
            self.resolve_stmt(statement);
            return;
        };
        if self.lookup_in_scope(self.current_scope, name).is_some() {
            self.resolve_stmt(statement);
            return;
        }
        self.resolve_expr(value);
        if let Some(id) = self.define(DefKind::Local, name, statement.span, self.current_owner) {
            self.record_reference(name, id, target.span);
        }
    }

    pub(super) fn resolve_let_initializers(&mut self, let_stmt: &LetStmt, span: ByteSpan) {
        if let Some(ty) = &let_stmt.ty {
            self.resolve_type(ty, span);
        }
        if let Some(init) = &let_stmt.init {
            self.resolve_expr(init);
        }
    }
}
