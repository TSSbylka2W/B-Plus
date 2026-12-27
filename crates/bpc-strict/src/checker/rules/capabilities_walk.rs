use super::capabilities::{Capability, CapabilityInfo, CapabilityIssue, capability_from_type};
use super::capabilities_needs::declared_capabilities;
use super::index::Index;
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{Block, Expr, ExprKind, FunctionItem, LetStmt, Stmt, StmtKind};
use bpc_resolver::{DefId, DefKind};
use std::collections::{BTreeMap, BTreeSet};

pub(super) struct CapabilityScanner<'a> {
    pub(super) index: &'a Index,
    pub(super) info: &'a CapabilityInfo,
    pub(super) trusted: bool,
    caps: BTreeMap<DefId, Capability>,
    pub(super) available: BTreeSet<Capability>,
    pub(super) issues: &'a mut Vec<CapabilityIssue>,
}

impl<'a> CapabilityScanner<'a> {
    pub(super) fn for_function(
        index: &'a Index,
        info: &'a CapabilityInfo,
        issues: &'a mut Vec<CapabilityIssue>,
        function: &FunctionItem,
        item_span: ByteSpan,
        function_id: Option<DefId>,
        trusted: bool,
    ) -> Self {
        let mut caps = BTreeMap::new();
        if let Some(function_id) = function_id {
            for (position, param) in function.params.iter().enumerate() {
                if let Some(cap) = info.param_cap(function_id, position)
                    && let Some(param_id) = index.local_at(item_span, &param.name)
                {
                    caps.insert(param_id, cap);
                }
            }
        }
        let mut available: BTreeSet<Capability> = caps.values().copied().collect();
        available.extend(declared_capabilities(function));
        Self {
            index,
            info,
            trusted,
            caps,
            available,
            issues,
        }
    }

    pub(super) fn for_root(
        index: &'a Index,
        info: &'a CapabilityInfo,
        issues: &'a mut Vec<CapabilityIssue>,
    ) -> Self {
        Self {
            index,
            info,
            trusted: true,
            caps: BTreeMap::new(),
            available: BTreeSet::new(),
            issues,
        }
    }

    pub(super) fn issue(
        &mut self,
        code: &'static str,
        message: String,
        span: ByteSpan,
        help: &str,
    ) {
        self.issues
            .push(CapabilityIssue::new(code, message, span, help));
    }

    pub(super) fn scan_block(&mut self, block: &Block) {
        for statement in &block.statements {
            self.scan_stmt(statement);
        }
    }

    pub(super) fn scan_stmt(&mut self, statement: &Stmt) {
        match &statement.kind {
            StmtKind::Let(let_stmt) => self.scan_let(statement, let_stmt),
            StmtKind::Expr(expr) => self.scan_expr(expr),
            StmtKind::ForRange(for_range) => {
                self.scan_expr(&for_range.start);
                self.scan_expr(&for_range.end);
                self.scan_block(&for_range.body);
            }
            StmtKind::ForC(for_c) => {
                self.scan_stmt(&for_c.init);
                self.scan_expr(&for_c.condition);
                self.scan_stmt(&for_c.step);
                self.scan_block(&for_c.body);
            }
            StmtKind::While { condition, body } => {
                self.scan_expr(condition);
                self.scan_block(body);
            }
            StmtKind::Loop(body) => self.scan_block(body),
        }
    }

    fn scan_let(&mut self, statement: &Stmt, let_stmt: &LetStmt) {
        let annotated = let_stmt.ty.as_ref().and_then(capability_from_type);
        let Some(init) = &let_stmt.init else {
            return;
        };
        let init_cap = self.expr_cap(init);
        self.scan_expr(init);
        let Some(id) = self.index.local_at(statement.span, &let_stmt.name) else {
            return;
        };
        if let Some(expected) = annotated {
            match init_cap {
                Some(actual) if actual == expected => self.bind_cap(id, expected),
                Some(actual) => {
                    self.issue(
                        "E0430",
                        format!(
                            "capability value of type `{}` cannot initialize `{}`",
                            actual.label(),
                            expected.label()
                        ),
                        init.span,
                        "pass a capability parameter or the matching `cap_*()` constructor",
                    );
                    self.bind_cap(id, expected);
                }
                None => {
                    self.issue(
                        "E0430",
                        format!("value is not a `{}` capability", expected.label()),
                        init.span,
                        "pass a capability parameter or the matching `cap_*()` constructor",
                    );
                }
            }
        } else if let Some(actual) = init_cap {
            self.bind_cap(id, actual);
        }
    }

    fn bind_cap(&mut self, id: DefId, cap: Capability) {
        self.caps.insert(id, cap);
        self.available.insert(cap);
    }

    pub(super) fn expr_cap(&self, expr: &Expr) -> Option<Capability> {
        match &expr.kind {
            ExprKind::Identifier(_) => self
                .index
                .ref_at(expr.span)
                .and_then(|id| self.caps.get(&id).copied()),
            ExprKind::Paren(inner) => self.expr_cap(inner),
            ExprKind::Call { callee, .. } => self.constructor_cap(callee),
            _ => None,
        }
    }

    fn constructor_cap(&self, callee: &Expr) -> Option<Capability> {
        let ExprKind::Identifier(name) = &callee.kind else {
            return None;
        };
        let id = self.index.ref_at(callee.span)?;
        if self.index.def_kind(id) != Some(DefKind::BuiltinFunction) {
            return None;
        }
        Capability::from_constructor(name)
    }

    pub(super) fn scan_expr(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::Identifier(_) => self.check_global_ref(expr),
            ExprKind::Call { callee, args } => self.scan_call(expr, callee, args),
            ExprKind::Binary { left, right, .. } => {
                self.scan_expr(left);
                self.scan_expr(right);
            }
            ExprKind::Unary { operand, .. } => self.scan_expr(operand),
            ExprKind::Member { object, .. } => self.scan_expr(object),
            ExprKind::Index { object, index } => {
                self.scan_expr(object);
                self.scan_expr(index);
            }
            ExprKind::Array(elements) => {
                for element in elements {
                    self.scan_expr(element);
                }
            }
            ExprKind::ArrayRepeat { element, .. } => self.scan_expr(element),
            ExprKind::StructLiteral { fields, .. } => {
                for field in fields {
                    self.scan_expr(&field.value);
                }
            }
            ExprKind::If {
                condition,
                then_branch,
                else_branch,
            } => {
                self.scan_expr(condition);
                self.scan_block(then_branch);
                if let Some(branch) = else_branch {
                    self.scan_expr(branch);
                }
            }
            ExprKind::Match { scrutinee, arms } => {
                self.scan_expr(scrutinee);
                for arm in arms {
                    if let Some(guard) = &arm.guard {
                        self.scan_expr(guard);
                    }
                    self.scan_expr(&arm.body);
                }
            }
            ExprKind::Block(block) => self.scan_block(block),
            ExprKind::Range { start, end, .. } => {
                if let Some(start) = start {
                    self.scan_expr(start);
                }
                if let Some(end) = end {
                    self.scan_expr(end);
                }
            }
            ExprKind::Assign { target, value, .. } => {
                self.scan_expr(target);
                self.scan_expr(value);
            }
            ExprKind::Return(Some(value)) => self.scan_expr(value),
            ExprKind::Try(inner)
            | ExprKind::Paren(inner)
            | ExprKind::Cast { operand: inner, .. } => self.scan_expr(inner),
            _ => {}
        }
    }

    fn scan_call(&mut self, expr: &Expr, callee: &Expr, args: &[Expr]) {
        self.scan_expr(callee);
        if let ExprKind::Identifier(name) = &callee.kind
            && let Some(id) = self.index.ref_at(callee.span)
        {
            match self.index.def_kind(id) {
                Some(DefKind::BuiltinFunction) => self.check_builtin_call(expr, name),
                Some(DefKind::Function) => self.check_user_call(expr, id, args),
                _ => {}
            }
        }
        for arg in args {
            self.scan_expr(arg);
        }
    }

    fn check_global_ref(&mut self, expr: &Expr) {
        let Some(id) = self.index.ref_at(expr.span) else {
            return;
        };
        if !matches!(
            self.index.def_kind(id),
            Some(DefKind::Global | DefKind::StateVariable)
        ) {
            return;
        }
        if self.trusted || self.available.contains(&Capability::Global) {
            return;
        }
        self.issue(
            "E0430",
            "global state access requires `Global` capability".to_owned(),
            expr.span,
            "add a `Global` capability parameter or declare `needs Global` on the function",
        );
    }
}
