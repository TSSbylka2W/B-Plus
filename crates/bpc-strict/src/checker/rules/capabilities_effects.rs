use super::capabilities::Capability;
use super::index::Index;
use bpc_parser::ast::{Block, Expr, ExprKind, FunctionItem, Stmt, StmtKind};
use bpc_resolver::{DefId, DefKind};
use std::collections::BTreeSet;

#[derive(Default)]
pub(super) struct Effects {
    pub caps: BTreeSet<Capability>,
    pub callees: BTreeSet<DefId>,
}

pub(super) fn function_effects(function: &FunctionItem, index: &Index) -> Effects {
    let mut effects = Effects::default();
    effects.collect_block(&function.body, index);
    effects
}

impl Effects {
    fn collect_block(&mut self, block: &Block, index: &Index) {
        for statement in &block.statements {
            self.collect_stmt(statement, index);
        }
    }

    fn collect_stmt(&mut self, statement: &Stmt, index: &Index) {
        match &statement.kind {
            StmtKind::Let(let_stmt) => {
                if let Some(init) = &let_stmt.init {
                    self.collect_expr(init, index);
                }
            }
            StmtKind::Expr(expr) => self.collect_expr(expr, index),
            StmtKind::ForRange(for_range) => {
                self.collect_expr(&for_range.start, index);
                self.collect_expr(&for_range.end, index);
                self.collect_block(&for_range.body, index);
            }
            StmtKind::ForC(for_c) => {
                self.collect_stmt(&for_c.init, index);
                self.collect_expr(&for_c.condition, index);
                self.collect_stmt(&for_c.step, index);
                self.collect_block(&for_c.body, index);
            }
            StmtKind::While { condition, body } => {
                self.collect_expr(condition, index);
                self.collect_block(body, index);
            }
            StmtKind::Loop(body) => self.collect_block(body, index),
        }
    }

    fn collect_expr(&mut self, expr: &Expr, index: &Index) {
        match &expr.kind {
            ExprKind::Identifier(_) => self.collect_global_ref(expr, index),
            ExprKind::Call { callee, args } => {
                self.collect_call(callee, index);
                self.collect_expr(callee, index);
                for arg in args {
                    self.collect_expr(arg, index);
                }
            }
            ExprKind::Binary { left, right, .. } => {
                self.collect_expr(left, index);
                self.collect_expr(right, index);
            }
            ExprKind::Unary { operand, .. } => self.collect_expr(operand, index),
            ExprKind::Member { object, .. } => self.collect_expr(object, index),
            ExprKind::Index {
                object,
                index: subscript,
            } => {
                self.collect_expr(object, index);
                self.collect_expr(subscript, index);
            }
            ExprKind::Array(elements) => {
                for element in elements {
                    self.collect_expr(element, index);
                }
            }
            ExprKind::ArrayRepeat { element, .. } => self.collect_expr(element, index),
            ExprKind::StructLiteral { fields, .. } => {
                for field in fields {
                    self.collect_expr(&field.value, index);
                }
            }
            ExprKind::If {
                condition,
                then_branch,
                else_branch,
            } => {
                self.collect_expr(condition, index);
                self.collect_block(then_branch, index);
                if let Some(branch) = else_branch {
                    self.collect_expr(branch, index);
                }
            }
            ExprKind::Match { scrutinee, arms } => {
                self.collect_expr(scrutinee, index);
                for arm in arms {
                    if let Some(guard) = &arm.guard {
                        self.collect_expr(guard, index);
                    }
                    self.collect_expr(&arm.body, index);
                }
            }
            ExprKind::Block(block) => self.collect_block(block, index),
            ExprKind::Range { start, end, .. } => {
                if let Some(start) = start {
                    self.collect_expr(start, index);
                }
                if let Some(end) = end {
                    self.collect_expr(end, index);
                }
            }
            ExprKind::Assign { target, value, .. } => {
                self.collect_expr(target, index);
                self.collect_expr(value, index);
            }
            ExprKind::Return(Some(value)) => self.collect_expr(value, index),
            ExprKind::Try(inner)
            | ExprKind::Paren(inner)
            | ExprKind::Cast { operand: inner, .. } => self.collect_expr(inner, index),
            _ => {}
        }
    }

    fn collect_global_ref(&mut self, expr: &Expr, index: &Index) {
        let Some(id) = index.ref_at(expr.span) else {
            return;
        };
        if matches!(
            index.def_kind(id),
            Some(DefKind::Global | DefKind::StateVariable)
        ) {
            self.caps.insert(Capability::Global);
        }
    }

    fn collect_call(&mut self, callee: &Expr, index: &Index) {
        let ExprKind::Identifier(name) = &callee.kind else {
            return;
        };
        let Some(id) = index.ref_at(callee.span) else {
            return;
        };
        match index.def_kind(id) {
            Some(DefKind::BuiltinFunction) => {
                if let Some(cap) = Capability::from_effect(name) {
                    self.caps.insert(cap);
                }
                if matches!(
                    name.as_str(),
                    "net_tcp_connect" | "net_tcp_connect_timeout" | "net_udp_send_to"
                ) {
                    self.caps.insert(Capability::NetLocal);
                }
            }
            Some(DefKind::Function) => {
                self.callees.insert(id);
            }
            _ => {}
        }
    }
}
