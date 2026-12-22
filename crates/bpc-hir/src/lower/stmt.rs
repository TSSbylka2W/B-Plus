use super::{Binding, Lowerer};
use crate::stmt::{HirBlock, HirStmt, HirStmtKind};
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{
    AssignOp, Block, Expr, ExprKind, ForCStmt, ForRangeStmt, LetStmt, Stmt, StmtKind,
};
use bpc_typecheck::{IntKind, Ty};

impl Lowerer<'_> {
    pub fn lower_block(&mut self, block: &Block) -> HirBlock {
        self.push_env();
        let statements = block
            .statements
            .iter()
            .map(|statement| self.lower_stmt(statement))
            .collect();
        self.pop_env();
        HirBlock {
            statements,
            span: block.span,
        }
    }

    pub fn lower_stmt(&mut self, statement: &Stmt) -> HirStmt {
        let kind = match &statement.kind {
            StmtKind::Let(let_stmt) => self.lower_let(let_stmt, statement.span),
            StmtKind::Expr(expr) => HirStmtKind::Expr(self.lower_expr(expr)),
            StmtKind::ForRange(for_range) => {
                return self.lower_for_range(for_range, statement.span);
            }
            StmtKind::ForC(for_c) => return self.lower_for_c(for_c, statement.span),
            StmtKind::While { condition, body } => {
                let condition = self.lower_expr(condition);
                let body = self.lower_block(body);
                HirStmtKind::While { condition, body }
            }
            StmtKind::Loop(body) => HirStmtKind::Loop(self.lower_block(body)),
        };
        HirStmt::new(kind, statement.span)
    }

    fn lower_let(&mut self, let_stmt: &LetStmt, span: ByteSpan) -> HirStmtKind {
        let ty = let_stmt.ty.as_ref().map_or_else(
            || {
                let_stmt
                    .init
                    .as_ref()
                    .map_or(Ty::Any, |init| self.ty_of_expr(init))
            },
            |annotation| self.resolve_type(annotation),
        );
        let align = let_stmt
            .ty
            .as_ref()
            .and_then(bpc_parser::alignment_of)
            .unwrap_or(1);
        let flags = let_stmt
            .ty
            .as_ref()
            .map_or_default(bpc_parser::qualifier_flags);
        let init = let_stmt.init.as_ref().map(|init| self.lower_expr(init));
        let local = self.new_local(&let_stmt.name, ty, let_stmt.mutable, align, flags, span);
        self.bind(&let_stmt.name, Binding::Local(local));
        HirStmtKind::Let { local, init }
    }

    fn lower_for_range(&mut self, for_range: &ForRangeStmt, span: ByteSpan) -> HirStmt {
        let start_ty = self.ty_of_expr(&for_range.start);
        let start = self.lower_expr(&for_range.start);
        let end = self.lower_expr(&for_range.end);
        let loop_ty = if start_ty.is_integer() {
            start_ty
        } else {
            Ty::Int(IntKind::I64)
        };
        self.push_env();
        let local = self.new_local(
            &for_range.name,
            loop_ty,
            false,
            1,
            bpc_parser::QualifierFlags::default(),
            span,
        );
        self.bind(&for_range.name, Binding::Local(local));
        let body = self.lower_block(&for_range.body);
        self.pop_env();
        HirStmt::new(
            HirStmtKind::ForRange {
                local,
                start,
                end,
                inclusive: for_range.inclusive,
                body,
            },
            span,
        )
    }

    fn lower_for_c(&mut self, for_c: &ForCStmt, span: ByteSpan) -> HirStmt {
        self.push_env();
        let init = self.lower_for_c_init(&for_c.init);
        let condition = self.lower_expr(&for_c.condition);
        let step = self.lower_stmt(&for_c.step);
        let body = self.lower_block(&for_c.body);
        self.pop_env();
        HirStmt::new(
            HirStmtKind::ForC {
                init: Box::new(init),
                condition,
                step: Box::new(step),
                body,
            },
            span,
        )
    }

    fn lower_for_c_init(&mut self, init: &Stmt) -> HirStmt {
        if let Some((name, value)) = implicit_for_init(init)
            && self.lookup_binding(name).is_none()
        {
            let ty = self.ty_of_expr(value);
            let lowered = self.lower_expr(value);
            let local = self.new_local(
                name,
                ty,
                true,
                1,
                bpc_parser::QualifierFlags::default(),
                init.span,
            );
            self.bind(name, Binding::Local(local));
            return HirStmt::new(
                HirStmtKind::Let {
                    local,
                    init: Some(lowered),
                },
                init.span,
            );
        }
        self.lower_stmt(init)
    }

    pub fn lower_pipeline_statements(&mut self, statements: &[Stmt]) -> Vec<HirStmt> {
        statements
            .iter()
            .map(|statement| self.lower_pipeline_stmt(statement))
            .collect()
    }

    fn lower_pipeline_stmt(&mut self, statement: &Stmt) -> HirStmt {
        if let Some((target, value)) = pipeline_property(statement) {
            let lowered = self.lower_expr(value);
            return HirStmt::new(
                HirStmtKind::PropertyAssign {
                    target: target.to_owned(),
                    value: lowered,
                },
                statement.span,
            );
        }
        self.lower_stmt(statement)
    }
}

fn implicit_for_init(statement: &Stmt) -> Option<(&str, &Expr)> {
    let StmtKind::Expr(expr) = &statement.kind else {
        return None;
    };
    let ExprKind::Assign {
        target,
        op: AssignOp::Assign,
        value,
    } = &expr.kind
    else {
        return None;
    };
    let ExprKind::Identifier(name) = &target.kind else {
        return None;
    };
    Some((name.as_str(), value))
}

fn pipeline_property(statement: &Stmt) -> Option<(&str, &Expr)> {
    let StmtKind::Expr(expr) = &statement.kind else {
        return None;
    };
    let ExprKind::Assign {
        target,
        op: AssignOp::Assign,
        value,
    } = &expr.kind
    else {
        return None;
    };
    let ExprKind::Identifier(name) = &target.kind else {
        return None;
    };
    Some((name.as_str(), value))
}
