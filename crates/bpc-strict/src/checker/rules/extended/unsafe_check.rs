use super::Context;
use super::walk;
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{Block, Expr, ExprKind, ItemKind, Stmt, StmtKind, TypeExpr, UnaryOp};
use std::collections::BTreeSet;

struct Checker<'a, 'b> {
    ctx: &'a Context<'b>,
    out: &'a mut Vec<bpc_diagnostics::Diagnostic>,
    seen: BTreeSet<u32>,
}

pub(super) fn check_program(ctx: &Context<'_>, out: &mut Vec<bpc_diagnostics::Diagnostic>) {
    let mut checker = Checker {
        ctx,
        out,
        seen: BTreeSet::new(),
    };
    for item in ctx.program.items() {
        match &item.kind {
            ItemKind::Function(function) => {
                checker.check_name(&function.name, item.span);
                for param in &function.params {
                    checker.check_name(&param.name, item.span);
                    checker.check_type(&param.ty, item.span);
                }
                checker.check_type(&function.return_type, item.span);
                checker.check_block(&function.body);
            }
            ItemKind::Struct(item_struct) => {
                checker.check_name(&item_struct.name, item.span);
                for field in &item_struct.fields {
                    checker.check_name(&field.name, field.span);
                    checker.check_type(&field.ty, field.span);
                }
            }
            ItemKind::Enum(item_enum) => {
                checker.check_name(&item_enum.name, item.span);
                for variant in &item_enum.variants {
                    checker.check_name(&variant.name, item.span);
                    for field_ty in &variant.fields {
                        checker.check_type(field_ty, item.span);
                    }
                }
            }
            ItemKind::Global(statement) => checker.check_stmt(statement),
            ItemKind::Entry(entry) => checker.check_block(&entry.body),
            ItemKind::State(state) => {
                for member in &state.members {
                    match member {
                        bpc_parser::ast::StateMember::Var(statement) => {
                            checker.check_stmt(statement);
                        }
                        bpc_parser::ast::StateMember::Entry(block)
                        | bpc_parser::ast::StateMember::Exit(block) => {
                            checker.check_block(block);
                        }
                        bpc_parser::ast::StateMember::Transition(transition) => {
                            if let Some(guard) = &transition.guard {
                                checker.check_expr(guard);
                            }
                            if let Some(body) = &transition.body {
                                checker.check_block(body);
                            }
                        }
                    }
                }
            }
            ItemKind::Pipeline(pipeline) => {
                for resource in &pipeline.resources {
                    for statement in &resource.statements {
                        checker.check_stmt(statement);
                    }
                }
                for pass in &pipeline.passes {
                    for statement in &pass.statements {
                        checker.check_stmt(statement);
                    }
                }
            }
            ItemKind::Fire(fire) => {
                for arg in &fire.args {
                    checker.check_expr(arg);
                }
            }
            ItemKind::Import(_) | ItemKind::Trait(_) | ItemKind::Impl(_) => {}
        }
    }
}

impl Checker<'_, '_> {
    fn check_name(&mut self, name: &str, span: ByteSpan) {
        if name == "unsafe" {
            self.report(
                "E0515",
                "`unsafe` is forbidden in this crate".to_owned(),
                span,
                "remove the `unsafe` identifier or the crate-level `forbid(unsafe)` attribute",
            );
        }
    }

    fn check_type(&mut self, ty: &TypeExpr, span: ByteSpan) {
        match ty {
            TypeExpr::Pointer(_) => self.report(
                "E0515",
                "raw pointer types are forbidden by `#![forbid(unsafe)]`".to_owned(),
                span,
                "use references, arrays, or a safe wrapper instead of raw pointers",
            ),
            TypeExpr::Reference(inner)
            | TypeExpr::MutableReference(inner)
            | TypeExpr::Plastic(inner) => {
                self.check_type(inner, span);
            }
            TypeExpr::Array { element, .. } => self.check_type(element, span),
            TypeExpr::Function { params, ret } => {
                for param in params {
                    self.check_type(param, span);
                }
                self.check_type(ret, span);
            }
            TypeExpr::Named(_) | TypeExpr::Range { .. } => {}
        }
    }

    fn check_block(&mut self, block: &Block) {
        for statement in &block.statements {
            self.check_stmt(statement);
        }
    }

    fn check_stmt(&mut self, statement: &Stmt) {
        match &statement.kind {
            StmtKind::Let(let_stmt) => {
                self.check_name(&let_stmt.name, statement.span);
                if let Some(ty) = &let_stmt.ty {
                    self.check_type(ty, statement.span);
                }
                if let Some(init) = &let_stmt.init {
                    self.check_expr(init);
                }
            }
            StmtKind::Expr(expr) => self.check_expr(expr),
            StmtKind::ForRange(for_range) => {
                self.check_name(&for_range.name, statement.span);
                self.check_expr(&for_range.start);
                self.check_expr(&for_range.end);
                self.check_block(&for_range.body);
            }
            StmtKind::ForC(for_c) => {
                self.check_stmt(&for_c.init);
                self.check_expr(&for_c.condition);
                self.check_stmt(&for_c.step);
                self.check_block(&for_c.body);
            }
            StmtKind::While { condition, body } => {
                self.check_expr(condition);
                self.check_block(body);
            }
            StmtKind::Loop(body) => self.check_block(body),
        }
    }

    fn check_expr(&mut self, expr: &Expr) {
        walk::visit_expr(expr, &mut |node| match &node.kind {
            ExprKind::Identifier(name) if name == "unsafe" => {
                self.check_name(name, node.span);
            }
            ExprKind::Unary {
                op: UnaryOp::Dereference,
                ..
            } => self.report(
                "E0515",
                "pointer dereference is forbidden by `#![forbid(unsafe)]`".to_owned(),
                node.span,
                "use references or bounds-checked arrays instead of raw pointers",
            ),
            ExprKind::Cast { target, .. } => self.check_type(target, node.span),
            _ => {}
        });
    }

    fn report(&mut self, code: &str, message: String, span: ByteSpan, help: &str) {
        if self.seen.insert(span.start()) {
            self.ctx.report(self.out, code, message, span, help);
        }
    }
}
